//! The style file of the game: the sections, the palettes, the sprites,
//! the fonts and the cars.
//!
//! The module is split into files, so that no file grows too large:
//!
//! * `sty.rs` - the style file itself: the sections, the tile groups, the
//!   palettes, the cars and the objects.
//! * `sty/fonts.rs` - the fonts of the style file and their characters.
//! * `sty/sprites.rs` - the sprites of the style file and the deltas of the
//!   damage.
//! * `sty/deltas.rs` - the `DELX` and `DELS` chunks: the deltas of the
//!   damaged places of a car.
//! * `sty/tests.rs` - the tests of the style file.

mod deltas;
mod fonts;
mod sprites;
#[cfg(test)]
mod tests;

pub use deltas::*;
pub use fonts::*;

/// STY file header
#[derive(Debug, Clone, Copy)]
pub struct StyHeader {
    pub version: u16,
}

/// A parsed STY section
#[derive(Debug, Clone)]
pub struct StySection {
    pub section_type: [u8; 4],
    pub data: Vec<u8>,
}

/// The number of the first surface group of the `SPEC` section.
pub const SPEC_FIRST_GROUP: u8 = 2;

/// The number of the surface group that is the water.
///
/// The engine stores the group of a tile in the style and the ped asks for
/// the group of the block it stands on (`FUN_00465650`); the group 4 is the
/// water, so a ped that stands on a tile of this group is in the water
/// (`FUN_0041b0d0`).
pub const SPEC_WATER_GROUP: u8 = 4;

/// The number of surface groups in the `SPEC` section (2 to 10).
pub const SPEC_GROUP_COUNT: usize = 9;

/// The number of tiles of a style.
///
/// The tile number of a face is ten bits wide, so a style has 1024 tiles
/// (the graphics of the unused ones are not in the file).
pub const TILE_COUNT: usize = 1024;

/// The surface group of every tile of a style.
///
/// The `SPEC` section of the style lists the tiles of every surface group
/// and the engine turns the lists into a table: it keeps the group of a
/// tile at `style + 0x6c + tile * 4` (`FUN_004c0040`).  The ped looks the
/// group of a tile up with `FUN_00462fd0`.
///
/// The groups are numbered 2 to 10; the group 4 is the water.
#[derive(Debug, Clone, Default)]
pub struct TileGroups {
    /// The group of every tile (0 = the tile is in no group).
    groups: Vec<u8>,
}

impl TileGroups {
    /// Build the table from the data of the `SPEC` section.
    ///
    /// The section holds the groups 2 to 10 in this order: the first list
    /// is the group 2, the last the group 10.  Every list is a sequence of
    /// tile numbers (`u16`) that ends with a zero.
    pub fn from_spec(data: &[u8]) -> Self {
        let mut groups = vec![0u8; TILE_COUNT];
        let mut group = SPEC_FIRST_GROUP;
        let mut tiles = Vec::new();
        for chunk in data.chunks_exact(2) {
            let tile = u16::from_le_bytes([chunk[0], chunk[1]]);
            if tile == 0 {
                // The end of a list: the tiles belong to the group.
                for tile in tiles.drain(..) {
                    if let Some(slot) = groups.get_mut(tile as usize) {
                        *slot = group;
                    }
                }
                group += 1;
            } else {
                tiles.push(tile);
            }
        }
        Self { groups }
    }

    /// The group of a tile (0 = the tile is in no group).
    pub fn group(&self, tile: u16) -> u8 {
        self.groups.get(tile as usize).copied().unwrap_or(0)
    }

    /// Is the tile in the water group?
    pub fn is_water(&self, tile: u16) -> bool {
        self.group(tile) == SPEC_WATER_GROUP
    }
}

/// Parsed STY file
#[derive(Debug, Clone)]
pub struct StyFile {
    pub version: u16,
    pub sections: Vec<StySection>,
    /// The surface group of every tile (the `SPEC` section).
    pub tile_groups: TileGroups,
    /// The deltas of the sprites (the `DELX` and `DELS` sections).
    ///
    /// The deltas of the cars are the pictures of the damaged car: the
    /// dents, the broken lights and the broken doors are drawn over the
    /// picture of the car.
    pub deltas: DeltaStore,
}

/// A single tile graphic (8-bit palette indices)
#[derive(Debug, Clone)]
pub struct StyTile {
    pub tile_id: u16,
    pub width: u16,
    pub height: u16,
    pub pixels: Vec<u8>,
}

/// Palette lookup data extracted from PALB/PALX/PPAL.
#[derive(Debug, Clone)]
pub struct PaletteData {
    /// Virtual palette base for tiles (cumulative; always 0 in practice).
    pub tile_base: u16,
    /// Virtual palette base for sprites (cumulative tile palette count).
    pub sprite_base: u16,
    /// Virtual palette base for car remaps (`palette_types_enum::car_remaps_3`).
    pub car_remap_base: u16,
    /// Virtual palette base for ped remaps (`palette_types_enum::ped_remaps_4`).
    pub ped_remap_base: u16,
    /// Virtual palette base for code object remaps
    /// (`palette_types_enum::code_obj_remaps_5`).
    pub code_obj_remap_base: u16,
    /// Virtual palette base for map object remaps
    /// (`palette_types_enum::map_obj_remaps_6`).
    pub map_obj_remap_base: u16,
    /// PALX: virtual palette → physical palette number.
    pub phys_palette: Vec<u16>,
    /// PPAL: physical palettes, 64 per 64K page, colour-major.
    pub ppal: Vec<u8>,
}

/// Which palette a sprite should be decoded with.
///
/// GTA2 selects a sprite's palette independently of its pixel data: normal
/// sprites use the palette belonging to their own global SPRX entry, while
/// remapped sprites (cars, peds, ...) use one of the shared remap palettes.
/// `Sprite::SetRemap` (`sprite.cpp`) sets the palette *type*, not the graphic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpritePalette {
    /// The sprite's own palette (`palette_types_enum::sprites_2`).
    Own,
    /// A shared ped-remap palette (`palette_types_enum::ped_remaps_4`).
    PedRemap(u8),
    /// A shared code object remap palette
    /// (`palette_types_enum::code_obj_remaps_5`).
    CodeObjRemap(u8),
    /// A shared car remap palette (`palette_types_enum::car_remaps_3`).
    CarRemap(u8),
}

/// One entry of the `CARI` section: car info for a car model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyCarInfo {
    /// The car model ID.
    pub model: u8,
    /// The sprite index within the car sprite range
    /// (`sprite_graphic_bases()[0] + sprite`).
    ///
    /// This is the *cumulative* sprite number the engine computes in
    /// `gtx_0x106C::BuildCarInfoContainer_5AA9A0`, not the raw byte of the
    /// `CARI` entry.
    pub sprite: u8,
    /// The car width in pixels.
    pub w: u8,
    /// The car height in pixels.
    pub h: u8,
    /// The number of remap palettes.
    pub num_remaps: u8,
    /// The number of doors.
    pub num_doors: u8,
    /// The `info_flags` byte of the entry (`car_info_flag`).
    ///
    /// Bit 0x10 (`car_info_flag::trailer`) marks a trailer: the engine's
    /// `Car::IsTrailerInfo_421640` refuses to enter those, so the container
    /// (the car model 65) cannot be driven.
    pub info_flags: u8,
    /// The car's rating byte: 0-9 "bad", 10-19 "average", 20-29 "good" and
    /// 99 keeps the model out of the traffic altogether.
    ///
    /// `CarManager::DistributeCarsByRating_444980` weights every model with
    /// `rating % 10` entries in the good/bad/average list the traffic picks
    /// its models from.
    pub rating: u8,
    pub passengers: u8,
    pub wreck: u8,
    pub front_wheel_offset: i8,
    pub rear_wheel_offset: i8,
    pub front_window_offset: i8,
    pub rear_window_offset: i8,
    pub info_flags_2: u8,
    pub doors: Vec<door_info>,
    /// (`Car::AssignRandomRemap_43A7D0`).
    ///
    /// The last pick is "no remap" - the car keeps its own palette
    /// (`Sprite::SetPaletteSprites_420700`), so the list has
    /// `num_remaps + 1` entries in the engine's own numbering.
    pub remaps: Vec<u8>,
}

/// Door entry for ped entry/exit position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct door_info {
    /// X position relative to car centre (see special case above).
    pub rx: i8,
    /// Y position relative to car centre.
    pub ry: i8,
}

impl StyCarInfo {
    /// Does the model carry the given `info_flags` bit?
    fn has_flag(&self, flag: CarInfoFlag) -> bool {
        self.info_flags & flag as u8 != 0
    }

    /// `car_info::IsTrailer` (0x41FF00): the model is a trailer.
    ///
    /// A trailer cannot be entered (`Car::IsTrailerInfo_421640`).
    pub fn is_trailer(&self) -> bool {
        self.has_flag(CarInfoFlag::Trailer)
    }

    /// `car_info::IsTruckCab` (0x41FEA0): the car can pull a trailer.
    pub fn is_truck_cab(&self) -> bool {
        self.has_flag(CarInfoFlag::TruckCab)
    }

    /// `Car::IsEmergency_421670` (`Car.hpp:833`): the car has the lights of
    /// a police car, an ambulance or an FBI car.
    pub fn is_emergency(&self) -> bool {
        self.has_flag(CarInfoFlag::Emergency)
    }

    /// `Car::HasRoofLight_4216A0` (`Car.hpp:885`): the car has a light on
    /// its roof.
    pub fn has_roof_light(&self) -> bool {
        self.has_flag(CarInfoFlag::RoofLight)
    }

    /// `Car::IsTaxi_4216B0` (`Car.hpp:897`): the car has the sign of a taxi.
    pub fn is_taxi(&self) -> bool {
        self.has_flag(CarInfoFlag::TaxiLight)
    }

    /// `Car::HasBottomRoofLight_4216C0` (`Car.hpp:903`).
    pub fn has_bottom_roof_light(&self) -> bool {
        self.has_flag(CarInfoFlag::BottomRoofLight)
    }

    /// `Car::HasTopRoofLights_4216D0` (`Car.hpp:909`).
    pub fn has_top_roof_lights(&self) -> bool {
        self.has_flag(CarInfoFlag::TopRoofLights)
    }

    /// `car_info::IsHeavy` (0x41FEA0): the car crushes the other cars.
    pub fn is_heavy(&self) -> bool {
        self.info_flags_2 & CarInfoFlag2::Heavy as u8 != 0
    }

    /// `Car::HasPopupHeadlights_4216E0` (`Car.hpp:879`): the headlights of
    /// the car pop up.
    pub fn has_popup_headlights(&self) -> bool {
        self.info_flags_2 & CarInfoFlag2::PopupHeadlights as u8 != 0
    }
}

/// The bits of the `info_flags` byte of a car model (`car_info_flag`).
///
/// The engine's `car_info_flag` namespace (`Source/gtx_0x106C.hpp:77-89`):
///
/// ```text
/// emergency = 0x2         roof_light = 0x4        truck_cab = 0x8
/// trailer = 0x10          taxi_light = 0x20       bottom_roof_light = 0x40
/// top_roof_lights = 0x80
/// ```
///
/// The bits are read by the engine through the helpers of `car_info`
/// (`IsTruckCab` 0x41FEA0, `IsTrailer` 0x41FF00) and by `Car`
/// (`Car.hpp:833-909`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarInfoFlag {
    /// `emergency`: the lights of a police car or an ambulance.  The engine
    /// keeps these cars out of the respray (`ScriptThread.cpp:4765`).
    Emergency = 0x02,
    /// `roof_light`: a light on the roof of the car.
    RoofLight = 0x04,
    /// `truck_cab`: the car can pull a trailer (`car_info::IsTruckCab`).
    TruckCab = 0x08,
    /// `trailer`: the model is a trailer, it cannot be entered
    /// (`Car::IsTrailerInfo_421640`).
    Trailer = 0x10,
    /// `taxi_light`: the sign of a taxi.
    TaxiLight = 0x20,
    /// `bottom_roof_light`: a light at the bottom of the roof.
    BottomRoofLight = 0x40,
    /// `top_roof_lights`: the lights on the top of the roof.
    TopRoofLights = 0x80,
}

/// The bits of the `info_flags_2` byte of a car model (`car_info_flag2`).
///
/// The engine's `car_info_flag2` namespace (`Source/gtx_0x106C.hpp:92-99`):
/// `heavy = 0x1` and `popup_headlights = 0x2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarInfoFlag2 {
    /// `heavy`: the car crushes the other cars (`car_info::IsHeavy`).
    Heavy = 0x01,
    /// `popup_headlights`: the headlights pop up (`Car.hpp:879`).
    PopupHeadlights = 0x02,
}

/// The `trailer` bit of a car model's `info_flags` (`car_info_flag`).
/// Bit 0x10 marks a trailer.
pub const CAR_INFO_FLAG_TRAILER: u8 = CarInfoFlag::Trailer as u8;

/// One entry of the `OBJI` section: an object type and its sprite count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StyObjectInfo {
    /// The object type (the engine's "model" - the index a map object
    /// record uses).
    pub object_type: u8,
    /// How many sprites the object uses.
    pub sprites: u8,
}

/// A decoded sprite graphic: RGBA8 pixels, top row first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StySprite {
    pub width: u16,
    pub height: u16,
    /// `width * height * 4` bytes in RGBA order.
    pub pixels: Vec<u8>,
}

impl StyFile {
    /// Parse STY file data into sections.
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        if data.len() < 6 || &data[0..4] != b"GBST" {
            return Err("Not a valid STY file (missing GBST magic)".to_string());
        }

        let version = u16::from_le_bytes([data[4], data[5]]);
        let mut sections = Vec::new();
        let mut offset = 6;

        while offset + 8 <= data.len() {
            let section_type = [
                data[offset],
                data[offset + 1],
                data[offset + 2],
                data[offset + 3],
            ];
            let section_size = u32::from_le_bytes([
                data[offset + 4],
                data[offset + 5],
                data[offset + 6],
                data[offset + 7],
            ]) as usize;

            // Zero size means end of sections or invalid
            if section_size == 0 {
                break;
            }

            offset += 8;
            if offset + section_size > data.len() {
                return Err(format!(
                    "Section {:?} exceeds file size",
                    String::from_utf8_lossy(&section_type)
                ));
            }

            let section_data = data[offset..offset + section_size].to_vec();
            sections.push(StySection {
                section_type,
                data: section_data,
            });
            offset += section_size;
        }

        // The `SPEC` section holds the surface group of every tile.
        let tile_groups = match sections.iter().find(|s| s.section_type == *b"SPEC") {
            Some(section) => TileGroups::from_spec(&section.data),
            None => TileGroups::default(),
        };
        // The `DELX` and `DELS` sections hold the deltas of the sprites.
        let deltas = DeltaStore::parse(
            sections
                .iter()
                .find(|s| s.section_type == *b"DELX")
                .map(|section| section.data.as_slice())
                .unwrap_or(&[]),
            sections
                .iter()
                .find(|s| s.section_type == *b"DELS")
                .map(|section| section.data.as_slice())
                .unwrap_or(&[]),
        );

        Ok(StyFile {
            version,
            sections,
            tile_groups,
            deltas,
        })
    }

    /// Get a section by type (e.g., b"TILE", b"PPAL", b"PALX").
    pub fn get_section(&self, section_type: &[u8; 4]) -> Option<&StySection> {
        self.sections
            .iter()
            .find(|s| &s.section_type == section_type)
    }

    /// Get all sections of a given type.
    pub fn get_sections(&self, section_type: &[u8; 4]) -> Vec<&StySection> {
        self.sections
            .iter()
            .filter(|s| &s.section_type == section_type)
            .collect()
    }

    /// The tile lists of the `SPEC` section.
    ///
    /// The section holds the groups 2 to 10 in this order: the first list
    /// is the group 2, the last the group 10.  Every list is a sequence of
    /// tile numbers (`u16`) that ends with a zero.
    pub fn spec_groups(&self) -> Vec<Vec<u16>> {
        let Some(section) = self.get_section(b"SPEC") else {
            return Vec::new();
        };
        let mut groups = Vec::new();
        let mut tiles = Vec::new();
        for chunk in section.data.chunks_exact(2) {
            let tile = u16::from_le_bytes([chunk[0], chunk[1]]);
            if tile == 0 {
                groups.push(std::mem::take(&mut tiles));
            } else {
                tiles.push(tile);
            }
        }
        groups
    }

    /// The tiles of the water group (the group 4).
    ///
    /// These are the tiles the engine draws as the water, and the tiles a
    /// ped drowns on.
    pub fn water_tiles(&self) -> Vec<u16> {
        self.spec_groups()
            .get(SPEC_WATER_GROUP as usize - SPEC_FIRST_GROUP as usize)
            .cloned()
            .unwrap_or_default()
    }

    /// Extract palette data from PALX/PPAL/PALB sections.
    ///
    /// The STY format stores palettes as:
    /// - PALB: `palette_base` struct whose fields are palette *counts* per graphic
    ///   class (tile, sprite, car_remap, …). The actual bases are cumulative sums
    ///   with the first base set to 0 (GBH Style Format §"Palette Bases").
    /// - PALX: palette index `phys_palette[16384]` mapping virtual → physical palette numbers
    /// - PPAL: physical palettes: pages of 64 palettes × 256 BGRA doublewords.
    pub fn extract_palette_data(&self) -> Option<PaletteData> {
        let palb = self.get_section(b"PALB")?;
        let palx = self.get_section(b"PALX")?;
        let ppal = self.get_section(b"PPAL")?;

        // PALB holds counts; convert to cumulative bases. `tile` is always base 0.
        let mut bases = [0u16; 8];
        for i in 0..8 {
            if palb.data.len() < (i + 1) * 2 {
                return None;
            }
            bases[i] = u16::from_le_bytes([palb.data[i * 2], palb.data[i * 2 + 1]]);
        }
        let counts = bases;
        let mut cumulative = 0u16;
        let mut pb = [0u16; 8];
        for i in 0..8 {
            pb[i] = cumulative;
            cumulative = cumulative.saturating_add(counts[i]);
        }

        // PALX: 16384 u16 values = 32768 bytes
        let mut phys_palette = Vec::with_capacity(16384);
        for i in 0..16384 {
            if palx.data.len() < (i + 1) * 2 {
                break;
            }
            phys_palette.push(u16::from_le_bytes([palx.data[i * 2], palx.data[i * 2 + 1]]));
        }

        let ppal_data = ppal.data.clone();
        Some(PaletteData {
            tile_base: pb[0],
            sprite_base: pb[1],
            car_remap_base: pb[2],
            ped_remap_base: pb[3],
            code_obj_remap_base: pb[4],
            map_obj_remap_base: pb[5],
            phys_palette,
            ppal: ppal_data,
        })
    }

    /// Read one color from a physical palette.
    ///
    /// Physical palettes are stored in 64K pages, each holding 64 palettes of
    /// 256 BGRA doublewords, saved in doubleword-wide columns down the page:
    /// `offset = page*65536 + color*256 + palette_in_page*4`.
    fn physical_color(ppal: &[u8], phys_palette_num: usize, color: usize) -> [u8; 3] {
        let page = phys_palette_num / 64;
        let in_page = phys_palette_num % 64;
        let offset = page * 65536 + color * 256 + in_page * 4;
        if offset + 4 > ppal.len() {
            return [0, 0, 0];
        }
        // BGRA order: byte 0 = B, byte 1 = G, byte 2 = R, byte 3 = A
        [ppal[offset + 2], ppal[offset + 1], ppal[offset]]
    }

    /// Build the 256-color RGB palette for a virtual palette number.
    fn palette_for_virtual(pal_data: &Option<PaletteData>, virtual_palette: u16) -> [[u8; 3]; 256] {
        let mut palette = [[0u8; 3]; 256];
        let Some(pd) = pal_data else {
            return palette;
        };
        let phys = match pd.phys_palette.get(virtual_palette as usize) {
            Some(&p) => p as usize,
            None => return palette,
        };
        for (i, entry) in palette.iter_mut().enumerate() {
            *entry = Self::physical_color(&pd.ppal, phys, i);
        }
        palette
    }

    /// Build the 256-color RGB palette of a physical palette.
    ///
    /// The physical palettes are the ones the engine swaps at run time: a
    /// sprite is drawn with another one when the roll of the credits is
    /// coloured.  The front end style file holds a set of palettes for the
    /// credits font that no sprite of the file uses.
    fn palette_for_physical(pal_data: &Option<PaletteData>, phys: usize) -> [[u8; 3]; 256] {
        let mut palette = [[0u8; 3]; 256];
        let Some(pd) = pal_data else {
            return palette;
        };
        for (i, entry) in palette.iter_mut().enumerate() {
            *entry = Self::physical_color(&pd.ppal, phys, i);
        }
        palette
    }

    /// Cumulative SPRX bases for the six sprite categories in `SPRB`:
    /// car, ped, code object, map object, user and font.
    ///
    /// `SPRB` stores counts. The engine converts them with
    /// `gtx_0x106C::ConvertToVirtualOffsets_5AB1C0`, which yields the first
    /// base 0 and each following base equal to the sum of the preceding counts.
    pub fn sprite_graphic_bases(&self) -> Option<[u16; 6]> {
        let sprb = self.get_section(b"SPRB")?;
        let mut counts = [0u16; 6];
        for (i, count) in counts.iter_mut().enumerate() {
            if sprb.data.len() < (i + 1) * 2 {
                return None;
            }
            *count = u16::from_le_bytes([sprb.data[i * 2], sprb.data[i * 2 + 1]]);
        }
        let mut bases = [0u16; 6];
        let mut cumulative = 0u16;
        for (base, count) in bases.iter_mut().zip(counts) {
            *base = cumulative;
            cumulative = cumulative.saturating_add(count);
        }
        Some(bases)
    }

    /// Number of entries in the `SPRX` sprite index table.
    pub fn sprite_index_count(&self) -> usize {
        self.get_section(b"SPRX")
            .map(|s| s.data.len() / 8)
            .unwrap_or(0)
    }

    /// The map object info of the `OBJI` section.
    ///
    /// Every entry is two bytes: the object type (the engine's "model") and
    /// the number of sprites the object uses.  The engine's
    /// `ObjectDefinitions::CreateMapObjectDefinitions_533300` walks the list
    /// and gives every object type a slice of the map object sprites, so the
    /// first sprite of an object is the sum of the sprite counts of all the
    /// entries before it.
    pub fn map_object_info(&self) -> Vec<StyObjectInfo> {
        let Some(section) = self.get_section(b"OBJI") else {
            return Vec::new();
        };
        let mut info = Vec::with_capacity(section.data.len() / 2);
        for rec in section.data.chunks_exact(2) {
            info.push(StyObjectInfo {
                object_type: rec[0],
                sprites: rec[1],
            });
        }
        info
    }

    /// The global sprite index of a map object type's first sprite.
    ///
    /// `None` when the style file has no object info for that type.  The
    /// sprites of the map objects live in their own range of the sprite
    /// table (`sprite_types_enum::map_obj_5`).
    pub fn map_object_sprite(&self, object_type: u8) -> Option<usize> {
        let info = self.map_object_info();
        let mut sprite = 0usize;
        for entry in &info {
            if entry.object_type == object_type {
                let base = self.sprite_graphic_bases()?[3] as usize;
                return Some(base + sprite);
            }
            sprite += entry.sprites as usize;
        }
        None
    }

    /// The number of sprites a map object type uses.
    pub fn map_object_sprite_count(&self, object_type: u8) -> Option<usize> {
        self.map_object_info()
            .into_iter()
            .find(|entry| entry.object_type == object_type)
            .map(|entry| entry.sprites as usize)
    }

    /// The car info for a car model from the `CARI` section.
    ///
    /// The CARI entries are variable-length: 14 fixed bytes plus
    /// `num_remaps` remap bytes, plus `num_doors` door entries (2 bytes each).
    ///
    /// The `sprite` byte of an entry is *not* the sprite number.  The
    /// engine's `gtx_0x106C::BuildCarInfoContainer_5AA9A0` walks the whole
    /// section and turns the bytes into a running sprite number:
    ///
    /// ```text
    /// if (entry.sprite != 0) { total_sprite += last_car_sprite; last_car_sprite = entry.sprite; }
    /// entry.sprite = total_sprite;
    /// ```
    ///
    /// So an entry with a non-zero byte starts a new sprite, while an entry
    /// with a zero byte reuses the number of the entry before it.  The
    /// resulting number is the sprite's index inside the car sprite range.
    /// The car models that may appear in the traffic of this style
    /// (`gtx_0x106C::load_car_recycling_info_5AB3C0`, the `RECY` chunk):
    /// the sorted model ids the level recycles its traffic cars from,
    /// closed by the sentinel 255.
    ///
    /// `None` when the style has no `RECY` chunk, in which case every
    /// model may appear (`gtx_0x106C::IsCarModelInRecycleList_5AB380`
    /// answers true for every car then).  The gang cars are not on the
    /// list: the Zaibatsu Z-type (model 70) is recycled only as the car
    /// of its gang, never as a civilian.
    pub fn car_recycling_info(&self) -> Option<Vec<u8>> {
        let recy = self.get_section(b"RECY")?;
        Some(recy.data.clone())
    }

    pub fn car_info(&self) -> Option<Vec<StyCarInfo>> {
        let section = self.get_section(b"CARI")?;
        let mut info = Vec::new();
        let mut pos = 0;
        // The running sprite number of `BuildCarInfoContainer_5AA9A0`.
        let mut total_sprite: u8 = 0;
        let mut last_car_sprite: u8 = 0;
        while pos < section.data.len() {
            if pos + 14 > section.data.len() {
                break;
            }
            let model = section.data[pos];
            let raw_sprite = section.data[pos + 1];
            let w = section.data[pos + 2];
            let h = section.data[pos + 3];
            let num_remaps = section.data[pos + 4] as usize;
            let passengers = section.data[pos + 5];
            let wreck = section.data[pos + 6];
            let rating = section.data[pos + 7];
            let front_wheel_offset = section.data[pos + 8] as i8;
            let rear_wheel_offset = section.data[pos + 9] as i8;
            let front_window_offset = section.data[pos + 10] as i8;
            let rear_window_offset = section.data[pos + 11] as i8;
            let info_flags = section.data[pos + 12];
            let info_flags_2 = section.data[pos + 13];
            // The remap palettes come first, then the number of doors,
            // then `num_doors` two-byte door entries.
            let remap_start = pos + 14;
            let remap_end = remap_start + num_remaps;
            if remap_end > section.data.len() {
                break;
            }
            let remaps: Vec<u8> = section.data[remap_start..remap_end].to_vec();
            if remap_end + 1 > section.data.len() {
                break;
            }
            let num_doors = section.data[remap_end];
            let door_start = remap_end + 1;
            let door_len = num_doors as usize * 2;
            if door_start + door_len > section.data.len() {
                break;
            }
            let mut doors = Vec::with_capacity(num_doors as usize);
            for i in 0..num_doors as usize {
                let rx = section.data[door_start + i * 2] as i8;
                let ry = section.data[door_start + i * 2 + 1] as i8;
                doors.push(door_info { rx, ry });
            }
            pos = door_start + door_len;
            // `BuildCarInfoContainer_5AA9A0`: a non-zero byte starts a new
            // sprite, a zero byte reuses the current one.
            if raw_sprite != 0 {
                total_sprite = total_sprite.wrapping_add(last_car_sprite);
                last_car_sprite = raw_sprite;
            }
            info.push(StyCarInfo {
                model,
                sprite: total_sprite,
                w,
                h,
                num_remaps: num_remaps as u8,
                num_doors,
                passengers,
                wreck,
                front_wheel_offset,
                rear_wheel_offset,
                front_window_offset,
                rear_window_offset,
                info_flags_2,
                info_flags,
                remaps,
                doors,
                rating,
            });
        }
        Some(info)
    }

    /// The global sprite index of a car model's sprite.
    ///
    /// `None` when the style file has no car info for that model.  The
    /// sprites of cars live in the car sprite range
    /// (`sprite_graphic_bases()[0] + sprite`), where `sprite` is the
    /// cumulative sprite number of the `CARI` entry.
    pub fn car_sprite(&self, model: u8) -> Option<usize> {
        let base = self.sprite_graphic_bases()?[0] as usize;
        let info = self.car_info()?;
        info.into_iter()
            .find(|entry| entry.model == model)
            .map(|entry| base + entry.sprite as usize)
    }
}
