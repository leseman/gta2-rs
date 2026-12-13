//! GTA2 STY style file parser.
//! Contains tile graphics, palette data, and sprite information used by GMP maps.
//! Based on reverse engineering of the STY file format.
//!
//! File structure:
//!   Header:  GBST(4) + version(u16) at offset 0-5
//!   Sections: type([u8;4]) + size(u32) + data(size) starting at offset 6
//!
//! Known section types:
//!   TILE  - Tile graphics (ground, buildings, etc.)
//!   PPAL  - Palette or pixel data
//!   PALX  - Extended palette
//!   PALB  - Palette block (small)
//!   SPRB  - Sprite bitmap
//!   SPRG  - Sprite group
//!   SPRX  - Sprite index/lookup
//!   FONB  - Font data
//!   CARI  - Car info
//!   SPEC  - Special data
//!   DELX/DELS - Deletion data
//!   OBJI  - Object info
//!   RECY  - Recycle data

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

/// One font of the `FONB` section.
///
/// `FONB` starts with the number of fonts (`u16`), followed by the number
/// of glyph sprites of every font (`u16` each).  The fonts share the font
/// sprite range of `SPRB` (category 5) one after the other, so a font's
/// glyph sprites start at `base` and run for `size` sprites.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StyFontInfo {
    /// First glyph sprite of the font, relative to the font sprite range.
    pub base: u16,
    /// Number of glyph sprites of the font.
    pub size: u16,
}

/// The characters of the game's character set and their glyph index.
///
/// The fonts hold the printable ASCII characters from `!` (glyph 0) to `~`
/// (glyph 94) and then the accented characters of the Western European
/// languages, first in upper case (glyphs 95 to 117), then in lower case
/// (glyphs 118 to 139), and finally `Ñ`, `ñ`, `¿` and `¡` (glyphs 140 to
/// 143).
///
/// The table is the same in every font of every style file: `bil.sty` font
/// 6 has `Â` at glyph 97, `fstyle.sty` font 11 has it at glyph 97 as
/// well, and the German GXT file writes `Ö` as the code 0x91, which is
/// glyph 112 in both.
///
/// Not every font has every character: the menu fonts of the city styles
/// have the upper case characters only, the dialogue font has the lower
/// case ones as well.
pub const FONT_CHARSET: &[(char, u16)] = &[
    ('À', 95),
    ('Á', 96),
    ('Â', 97),
    ('Ä', 98),
    ('Æ', 99),
    ('Ç', 100),
    ('È', 101),
    ('É', 102),
    ('Ê', 103),
    ('Ë', 104),
    ('Ì', 105),
    ('Í', 106),
    ('Î', 107),
    ('Ï', 108),
    ('Ò', 109),
    ('Ó', 110),
    ('Ô', 111),
    ('Ö', 112),
    ('Ù', 113),
    ('Ú', 114),
    ('Û', 115),
    ('Ü', 116),
    ('ß', 117),
    ('à', 118),
    ('á', 119),
    ('â', 120),
    ('ä', 121),
    ('æ', 122),
    ('ç', 123),
    ('è', 124),
    ('é', 125),
    ('ê', 126),
    ('ë', 127),
    ('ì', 128),
    ('í', 129),
    ('î', 130),
    ('ï', 131),
    ('ò', 132),
    ('ó', 133),
    ('ô', 134),
    ('ö', 135),
    ('ù', 136),
    ('ú', 137),
    ('û', 138),
    ('ü', 139),
    ('Ñ', 140),
    ('ñ', 141),
    ('¿', 142),
    ('¡', 143),
];

/// The character of a code point in the game's character set.
///
/// The translation files of the game store their text as UTF-16, but the
/// characters outside ASCII use the code points of the game's own character
/// set: `0x83` is `Ä`, `0x91` is `Ö`, `0x96` is `ß` and `0x9a` is `ä`.
/// The codes are the same in every language.
pub fn font_charset_char(code: u16) -> Option<char> {
    FONT_CHARSET
        .iter()
        .find(|(_, glyph)| *glyph as u16 + 33 == code)
        .map(|(ch, _)| *ch)
}

/// The glyph of a character of the game's character set.
///
/// See [`FONT_CHARSET`] for the table.
pub fn font_charset_glyph(ch: char) -> Option<usize> {
    FONT_CHARSET
        .iter()
        .find(|(c, _)| *c == ch)
        .map(|(_, glyph)| *glyph as usize)
}

/// The upper case of a character, without the special cases of
/// [`char::to_uppercase`].
///
/// `to_uppercase` turns `ß` into `SS`, but the fonts have a glyph for `ß`,
/// so its upper case stays `ß`.
pub fn font_uppercase(ch: char) -> char {
    match ch {
        'à' => 'À',
        'á' => 'Á',
        'â' => 'Â',
        'ã' => 'Ã',
        'ä' => 'Ä',
        'å' => 'Å',
        'æ' => 'Æ',
        'ç' => 'Ç',
        'è' => 'È',
        'é' => 'É',
        'ê' => 'Ê',
        'ë' => 'Ë',
        'ì' => 'Ì',
        'í' => 'Í',
        'î' => 'Î',
        'ï' => 'Ï',
        'ð' => 'Ð',
        'ñ' => 'Ñ',
        'ò' => 'Ò',
        'ó' => 'Ó',
        'ô' => 'Ô',
        'õ' => 'Õ',
        'ö' => 'Ö',
        'ø' => 'Ø',
        'ù' => 'Ù',
        'ú' => 'Ú',
        'û' => 'Û',
        'ü' => 'Ü',
        'ý' => 'Ý',
        'þ' => 'Þ',
        'ÿ' => 'Ÿ',
        _ => ch.to_ascii_uppercase(),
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

    /// The fonts of the `FONB` section.
    ///
    /// The section is a `u16` count followed by that many `u16` glyph
    /// counts; the fonts are laid out back to back in the font sprite range
    /// of `SPRB`, so the base of every font is the sum of the sizes before
    /// it.  Returns an empty list when the style file has no `FONB` section.
    ///
    /// The city styles (`wil`, `bil`, `ste`) hold seven fonts of
    /// `[144, 144, 144, 1, 1, 145, 144]` glyphs, which is the engine's
    /// font 0 (the big in-game font) through font 6 (the menu font).  The
    /// frontend style `fstyle` holds fourteen fonts instead.
    pub fn fonts(&self) -> Vec<StyFontInfo> {
        let Some(section) = self.get_section(b"FONB") else {
            return Vec::new();
        };
        if section.data.len() < 2 {
            return Vec::new();
        }
        let count = u16::from_le_bytes([section.data[0], section.data[1]]) as usize;
        let mut fonts = Vec::with_capacity(count);
        let mut base = 0u16;
        for i in 0..count {
            let offset = 2 + i * 2;
            if offset + 2 > section.data.len() {
                break;
            }
            let size = u16::from_le_bytes([section.data[offset], section.data[offset + 1]]);
            fonts.push(StyFontInfo { base, size });
            base = base.saturating_add(size);
        }
        fonts
    }

    /// The font sprite of a glyph.
    ///
    /// `glyph` is the index within the font; the result is the global `SPRX`
    /// index, i.e. the font sprite range of `SPRB` (category 5) plus the
    /// font's base plus the glyph.
    ///
    /// `None` when the style file has no such font, or when the glyph is
    /// outside the font.
    pub fn font_glyph_sprite_index(&self, font: usize, glyph: usize) -> Option<usize> {
        let info = self.fonts().into_iter().nth(font)?;
        if glyph >= info.size as usize {
            return None;
        }
        let font_base = self.sprite_graphic_bases()?[5] as usize;
        Some(font_base + info.base as usize + glyph)
    }

    /// The size of a glyph of a font, in the pixels of the style file.
    ///
    /// The engine reads the sizes of the glyphs from the `SPRX` entries, so
    /// the size is known even for the slots that hold no pixels - the engine
    /// uses the width of glyph 77 as the advance of a space and the height of
    /// the glyph of `A` as the height of a line of text.
    pub fn font_glyph_size(&self, font: usize, glyph: usize) -> Option<(u16, u16)> {
        let index = self.font_glyph_sprite_index(font, glyph)?;
        let sprx = self.get_section(b"SPRX")?;
        let entry = index.checked_mul(8)?;
        if entry + 8 > sprx.data.len() {
            return None;
        }
        Some((sprx.data[entry + 4] as u16, sprx.data[entry + 5] as u16))
    }

    /// Decode one glyph of a font.
    ///
    /// `glyph` is the index within the font, see [`StyFile::font_glyph_sprite_index`].
    pub fn parse_font_glyph(
        &self,
        pal_data: &Option<PaletteData>,
        font: usize,
        glyph: usize,
    ) -> Option<StySprite> {
        let sprite = self.font_glyph_sprite_index(font, glyph)?;
        self.parse_sprite(pal_data, sprite, SpritePalette::Own)
    }

    /// Decode one glyph of a font with another *physical* palette.
    ///
    /// The engine swaps the palette of the font at run time to colour the
    /// lines of the credits roll: the front end style file holds a set of
    /// palettes for the credits font - one for every colour of the roll -
    /// and no sprite of the file uses them.  The glyphs are the same; only
    /// the colours of the palette they are drawn with are different.
    ///
    /// (Reverse engineered from `gta2.exe`: the routine at `0x449d70` parses
    /// the GXT entry `credits` and stores a colour index in every line of the
    /// roll, and the text system turns that index into a palette with the
    /// routine at `0x482410`.)
    pub fn parse_font_glyph_with_palette(
        &self,
        pal_data: &Option<PaletteData>,
        font: usize,
        glyph: usize,
        physical_palette: u16,
    ) -> Option<StySprite> {
        let sprite = self.font_glyph_sprite_index(font, glyph)?;
        self.parse_sprite_with_physical_palette(pal_data, sprite, physical_palette)
    }

    /// The glyph of the character in a font.
    ///
    /// The glyphs start at the exclamation mark: the engine indexes them by
    /// `char_code - 33`, so glyph 0 is `!`, glyph 15 is `0` and glyph 32 is
    /// `A`.  The accented characters follow at glyph 95; see
    /// [`FONT_CHARSET`] for their order.  The fonts do **not** contain the
    /// space - the text system inserts the space itself.
    ///
    /// `None` when the character is before `!`, when the font is too small
    /// for it, or when the character is not in the character set.
    pub fn font_char_glyph(&self, font: usize, ch: char) -> Option<usize> {
        let glyph = if ch.is_ascii() {
            (ch as u32).checked_sub(33)? as usize
        } else {
            font_charset_glyph(ch)?
        };
        if glyph >= self.fonts().get(font)?.size as usize {
            return None;
        }
        Some(glyph)
    }

    /// The global `SPRX` index of the glyph of a character.
    ///
    /// See [`StyFile::font_char_glyph`] for the character-to-glyph mapping.
    pub fn font_char_sprite(&self, font: usize, ch: char) -> Option<usize> {
        let glyph = self.font_char_glyph(font, ch)?;
        self.font_glyph_sprite_index(font, glyph)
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

    /// Decode one global `SPRX` sprite entry with the requested palette.
    ///
    /// `index` is the global index into `SPRX` (for peds this is
    /// `sprite_graphic_bases()[1] + local_ped_sprite`). Sprite pixels are
    /// 8-bit palette indices stored in `SPRG` with a 256-byte row stride,
    /// exactly like the engine's `sprite_index::CopyPixels_5ABB00`.
    pub fn parse_sprite(
        &self,
        pal_data: &Option<PaletteData>,
        index: usize,
        palette: SpritePalette,
    ) -> Option<StySprite> {
        pal_data.as_ref()?;
        let colors = self.sprite_colors(pal_data, index, palette);
        self.decode_sprite(pal_data, index, &colors)
    }

    /// The colours of a sprite with the given palette.
    ///
    /// The palette of a sprite is the one of its own global `SPRX` entry or
    /// one of the shared remap palettes.
    fn sprite_colors(
        &self,
        pal_data: &Option<PaletteData>,
        index: usize,
        palette: SpritePalette,
    ) -> [[u8; 3]; 256] {
        let Some(pd) = pal_data.as_ref() else {
            return [[0u8; 3]; 256];
        };
        let virtual_palette = match palette {
            SpritePalette::Own => pd.sprite_base.wrapping_add(index as u16),
            SpritePalette::PedRemap(remap) => pd.ped_remap_base.wrapping_add(remap as u16),
            SpritePalette::CodeObjRemap(remap) => pd.code_obj_remap_base.wrapping_add(remap as u16),
            SpritePalette::CarRemap(remap) => pd.car_remap_base.wrapping_add(remap as u16),
        };
        Self::palette_for_virtual(pal_data, virtual_palette)
    }

    /// The palette indices of a sprite in the page layout of the engine.
    ///
    /// The engine stores the pixels of a sprite with a stride of 256 bytes
    /// (`sprite_index::CopyPixels_5ABB00`, reG2
    /// `Source/gtx_0x106C.cpp:1303`), and the deltas of the style file
    /// use that layout.
    fn sprite_page(&self, index: usize) -> Option<(usize, usize, Vec<u8>)> {
        let sprx = self.get_section(b"SPRX")?;
        let sprg = self.get_section(b"SPRG")?;
        let entry = index.checked_mul(8)?;
        if entry + 8 > sprx.data.len() {
            return None;
        }
        let data_ptr = u32::from_le_bytes([
            sprx.data[entry],
            sprx.data[entry + 1],
            sprx.data[entry + 2],
            sprx.data[entry + 3],
        ]) as usize;
        let width = sprx.data[entry + 4] as usize;
        let height = sprx.data[entry + 5] as usize;
        if width == 0 || height == 0 {
            return None;
        }
        let mut indices = vec![0u8; height * SPRITE_PAGE_STRIDE];
        for y in 0..height {
            let row = data_ptr + y * SPRITE_PAGE_STRIDE;
            if row + width > sprg.data.len() {
                return None;
            }
            indices[y * SPRITE_PAGE_STRIDE..y * SPRITE_PAGE_STRIDE + width]
                .copy_from_slice(&sprg.data[row..row + width]);
        }
        Some((width, height, indices))
    }

    /// The picture of a damaged sprite.
    ///
    /// `DamageAreaFlags::ApplyDamageDeltas_48F820` (reG2
    /// `Source/sprite.cpp:355`) walks the bits of the damage mask: the bits
    /// 0 to 21 are the deltas of the sprite itself, the bits 22 to 31 are
    /// the mirror images of the deltas 5 to 14
    /// (`sprite_delta::ApplyMirroredToPixels_5ABA40`).
    ///
    /// The result is the picture of the sprite with the deltas drawn over
    /// it - the dents and the broken lights of a damaged car.
    pub fn apply_damage_deltas(
        &self,
        pal_data: &Option<PaletteData>,
        sprite_index: usize,
        mask: u32,
        palette: SpritePalette,
    ) -> Option<StySprite> {
        pal_data.as_ref()?;
        let Some(deltas) = self.deltas.deltas_of(sprite_index as u16) else {
            return None;
        };
        let (width, height, mut indices) = self.sprite_page(sprite_index)?;
        // The bits of the mask: the bit 0 is the first delta.
        let mut remaining = mask;
        let mut delta_index = 0u32;
        let mut bit = 1u32;
        while remaining != 0 {
            if remaining & bit != 0 {
                let delta = if delta_index >= 22 {
                    deltas.get((delta_index - 17) as usize)
                } else {
                    deltas.get(delta_index as usize)
                };
                if let Some(delta) = delta {
                    if delta_index >= 22 {
                        delta.apply_mirrored(&mut indices, width);
                    } else {
                        delta.apply(&mut indices);
                    }
                }
                remaining &= !bit;
            }
            bit <<= 1;
            delta_index += 1;
        }
        // The picture with the colours of the palette.
        let colors = self.sprite_colors(pal_data, sprite_index, palette);
        let mut pixels = vec![0u8; width * height * 4];
        for y in 0..height {
            for x in 0..width {
                let color = indices[y * SPRITE_PAGE_STRIDE + x] as usize;
                if color == 0 {
                    continue;
                }
                let rgb = colors[color];
                let at = (y * width + x) * 4;
                pixels[at] = rgb[0];
                pixels[at + 1] = rgb[1];
                pixels[at + 2] = rgb[2];
                pixels[at + 3] = 255;
            }
        }
        Some(StySprite {
            width: width as u16,
            height: height as u16,
            pixels,
        })
    }

    /// Decode one global `SPRX` sprite entry with a physical palette.
    ///
    /// The palette of a sprite is the one the style file gives it, but the
    /// engine swaps it at run time for the roll of the credits; see
    /// [`StyFile::parse_font_glyph_with_palette`].
    pub fn parse_sprite_with_physical_palette(
        &self,
        pal_data: &Option<PaletteData>,
        index: usize,
        physical_palette: u16,
    ) -> Option<StySprite> {
        let colors = Self::palette_for_physical(pal_data, physical_palette as usize);
        self.decode_sprite(pal_data, index, &colors)
    }

    /// Decode the pixels of a sprite with the colours of a palette.
    fn decode_sprite(
        &self,
        pal_data: &Option<PaletteData>,
        index: usize,
        colors: &[[u8; 3]; 256],
    ) -> Option<StySprite> {
        let sprx = self.get_section(b"SPRX")?;
        let sprg = self.get_section(b"SPRG")?;
        let entry = index.checked_mul(8)?;
        if entry + 8 > sprx.data.len() {
            return None;
        }
        let data_ptr = u32::from_le_bytes([
            sprx.data[entry],
            sprx.data[entry + 1],
            sprx.data[entry + 2],
            sprx.data[entry + 3],
        ]) as usize;
        let width = sprx.data[entry + 4] as usize;
        let height = sprx.data[entry + 5] as usize;
        if width == 0 || height == 0 {
            return None;
        }

        pal_data.as_ref()?;

        let mut pixels = vec![0u8; width * height * 4];
        for y in 0..height {
            let row = data_ptr + y * 256;
            if row + width > sprg.data.len() {
                return None;
            }
            for x in 0..width {
                let color_idx = sprg.data[row + x] as usize;
                let dst = (y * width + x) * 4;
                if color_idx != 0 {
                    let rgb = colors[color_idx];
                    pixels[dst] = rgb[0];
                    pixels[dst + 1] = rgb[1];
                    pixels[dst + 2] = rgb[2];
                    pixels[dst + 3] = 255;
                }
            }
        }

        Some(StySprite {
            width: width as u16,
            height: height as u16,
            pixels,
        })
    }

    /// Get the RGB palette for a specific tile.
    ///
    /// The virtual palette number for a tile is `tile_id + tile_base`.
    pub fn get_tile_palette(pal_data: &Option<PaletteData>, tile_id: u16) -> [[u8; 3]; 256] {
        let virtual_palette = match pal_data {
            Some(pd) => tile_id.wrapping_add(pd.tile_base),
            None => return [[0u8; 3]; 256],
        };
        Self::palette_for_virtual(pal_data, virtual_palette)
    }

    /// Parse tile graphics from the TILE section.
    /// GTAMP docs confirm tiles 992-1022 are reserved, so only tiles 0-991 exist.
    /// Each tile is 64x64 pixels = 4096 bytes of 8-bit palette indices.
    /// Each tile uses its own virtual palette: tile_id + tile_palette_base.
    /// Returns Vec of 992 tiles (index = tile_id).
    pub fn parse_tiles(&self, pal_data: &Option<PaletteData>) -> Result<Vec<StyTile>, String> {
        let section = self.get_section(b"TILE").ok_or("TILE section not found")?;

        let data = &section.data;
        const TILE_SIZE: usize = 64 * 64; // 4096 bytes per tile
        const NUM_TILES: usize = 992; // GTAMP: tiles 0-991 exist, 992-1022 reserved

        if data.len() < NUM_TILES * TILE_SIZE {
            return Err(format!(
                "TILE section too small: {} bytes, need {} for {} tiles",
                data.len(),
                NUM_TILES * TILE_SIZE,
                NUM_TILES
            ));
        }

        let mut tiles = Vec::with_capacity(NUM_TILES);
        for tile_id in 0..NUM_TILES {
            let palette = Self::get_tile_palette(pal_data, tile_id as u16);
            let mut rgba = Vec::with_capacity(TILE_SIZE * 4);
            // Tiles are stored in 64K pages, each page being a 256x256 image
            // containing a 4x4 grid of 64x64 tiles. A tile is therefore a
            // sub-rectangle of its page: rows are 256 bytes apart, not 64.
            let page = tile_id / 16;
            let in_page = tile_id % 16;
            let tx = in_page % 4;
            let ty = in_page / 4;
            let page_offset = page * 65536;
            for y in 0..64 {
                let row_offset = page_offset + (ty * 64 + y) * 256 + tx * 64;
                for x in 0..64 {
                    let palette_idx = data[row_offset + x] as usize;
                    if palette_idx == 0 {
                        // Palette index 0 is always transparent (GBH style format).
                        rgba.push(0);
                        rgba.push(0);
                        rgba.push(0);
                        rgba.push(0);
                    } else {
                        let rgb = palette[palette_idx];
                        rgba.push(rgb[0]); // R
                        rgba.push(rgb[1]); // G
                        rgba.push(rgb[2]); // B
                        rgba.push(255); // A
                    }
                }
            }
            tiles.push(StyTile {
                tile_id: tile_id as u16,
                width: 64,
                height: 64,
                pixels: rgba,
            });
        }

        Ok(tiles)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `CARI` chunk holds 14 fixed bytes per model, then `num_remaps`
    /// remap bytes, a `num_doors` byte and `num_doors` two-byte door
    /// entries.  The fields `passengers`, `wreck`, the wheel/window offsets,
    /// `info_flags_2` and `doors` are read from it.
    #[test]
    fn cari_parses_door_and_damage_fields() {
        let neg = |v: i8| v as u8;
        let record: Vec<u8> = vec![
            7,       // model
            1,       // sprite (starts a new sprite)
            48,      // w
            32,      // h
            1,       // num_remaps
            4,       // passengers
            2,       // wreck
            25,      // rating
            neg(-3), // front_wheel_offset
            neg(-4), // rear_wheel_offset
            neg(-5), // front_window_offset
            neg(-6), // rear_window_offset
            0x10,    // info_flags: trailer
            0x03,    // info_flags_2
            9,       // remap[0]
            2,       // num_doors
            neg(-12),
            12,
            neg(-8),
            8, // doors[0] and doors[1] (rx, ry)
        ]
        .into_iter()
        .collect();
        let mut data = b"GBST".to_vec();
        data.extend_from_slice(&700u16.to_le_bytes()); // version
        data.extend_from_slice(b"CARI");
        data.extend_from_slice(&(record.len() as u32).to_le_bytes());
        data.extend_from_slice(&record);

        let sty = StyFile::parse(&data).expect("the style file");
        let infos = sty.car_info().expect("CARI");
        let car = infos.iter().find(|c| c.model == 7).expect("model 7");
        assert_eq!(car.passengers, 4);
        assert_eq!(car.wreck, 2);
        assert_eq!(car.front_wheel_offset, -3);
        assert_eq!(car.rear_wheel_offset, -4);
        assert_eq!(car.front_window_offset, -5);
        assert_eq!(car.rear_window_offset, -6);
        assert_eq!(car.info_flags, 0x10);
        assert_eq!(car.info_flags_2, 0x03);
        assert_eq!(car.num_remaps, 1);
        assert_eq!(car.remaps, vec![9]);
        assert_eq!(car.num_doors, 2);
        assert_eq!(
            car.doors,
            vec![door_info { rx: -12, ry: 12 }, door_info { rx: -8, ry: 8 }]
        );
    }

    #[test]
    fn test_parse_fstyle_sty() {
        let data = std::fs::read(crate::test_data::data_file("fstyle.sty"))
            .expect("fstyle.sty should exist");
        let sty = StyFile::parse(&data).expect("fstyle.sty should parse");

        assert_eq!(sty.version, 700);
        assert!(!sty.sections.is_empty());

        // Check for expected sections
        let section_types: Vec<[u8; 4]> = sty.sections.iter().map(|s| s.section_type).collect();
        assert!(section_types.contains(&b"PPAL"), "Should have PPAL section");
        assert!(section_types.contains(&b"PALX"), "Should have PALX section");
        assert!(section_types.contains(&b"SPRB"), "Should have SPRB section");
    }

    #[test]
    fn the_fonb_section_holds_the_fonts_of_the_city_styles() {
        for name in ["wil", "bil", "ste"] {
            let path = crate::test_data::data_file(&format!("{name}.sty"));
            let data = std::fs::read(&path).expect("the city style should exist");
            let sty = StyFile::parse(&data).expect("the city style should parse");

            let fonts = sty.fonts();
            assert_eq!(fonts.len(), 7, "{name} has seven fonts");
            let layout: Vec<(u16, u16)> = fonts.iter().map(|font| (font.base, font.size)).collect();
            assert_eq!(
                layout,
                [
                    (0, 144),
                    (144, 144),
                    (288, 144),
                    (432, 1),
                    (433, 1),
                    (434, 145),
                    (579, 144),
                ]
            );

            // The fonts fill the font sprite range of `SPRB` exactly.
            let font_sprites: u16 = fonts.iter().map(|font| font.size).sum();
            let bases = sty.sprite_graphic_bases().expect("SPRB");
            let sprx_entries = sty.sprite_index_count();
            assert_eq!(
                usize::from(font_sprites),
                sprx_entries - usize::from(bases[5]),
                "{name}: the fonts fill the font sprite range"
            );
        }
    }

    #[test]
    fn the_fonb_section_of_the_frontend_style_holds_its_own_fonts() {
        let data = std::fs::read(crate::test_data::data_file("fstyle.sty"))
            .expect("fstyle.sty should exist");
        let sty = StyFile::parse(&data).expect("fstyle.sty should parse");

        let fonts = sty.fonts();
        assert_eq!(fonts.len(), 14, "fstyle has fourteen fonts");
        let layout: Vec<(u16, u16)> = fonts.iter().map(|font| (font.base, font.size)).collect();
        assert_eq!(
            layout,
            [
                (0, 140),
                (140, 1),
                (141, 1),
                (142, 140),
                (282, 144),
                (426, 144),
                (570, 144),
                (714, 144),
                (858, 144),
                (1002, 144),
                (1146, 144),
                (1290, 144),
                (1434, 144),
                (1578, 144),
            ]
        );

        let sizes: Vec<u16> = fonts.iter().map(|font| font.size).collect();
        assert_eq!(
            sizes,
            [140, 1, 1, 140, 144, 144, 144, 144, 144, 144, 144, 144, 144, 144]
        );
    }

    /// A glyph points into the font sprite range of `SPRB`: the glyph of
    /// the exclamation mark of font 0 is the first font sprite, and the `A`
    /// of font 6 is 32 glyphs after the base of the font (the glyphs start
    /// at `!`, use `char_code - 33`, and the fonts have no space).
    #[test]
    fn a_font_glyph_points_at_the_font_sprite() {
        let data =
            std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
        let sty = StyFile::parse(&data).expect("wil.sty should parse");

        let font_base = sty.sprite_graphic_bases().expect("SPRB")[5] as usize;
        assert_eq!(font_base, 1366);
        assert_eq!(sty.font_char_sprite(0, '!'), Some(font_base));
        assert_eq!(
            sty.font_char_sprite(6, 'A'),
            Some(font_base + 579 + usize::from(b'A') - 33)
        );
        assert_eq!(sty.font_char_sprite(6, '0'), Some(font_base + 579 + 15));
        assert_eq!(sty.font_char_sprite(0, 'W'), Some(font_base + 87 - 33));

        // The fonts do not contain the space, a character before `!`, and a
        // glyph past the end of the font does not point at a sprite.
        assert_eq!(sty.font_char_sprite(0, ' '), None);
        assert_eq!(sty.font_char_sprite(0, '\n'), None);
        assert_eq!(sty.font_glyph_sprite_index(0, 144), None);
        assert_eq!(sty.font_glyph_sprite_index(7, 0), None);
    }

    /// The accented characters of the character set follow the ASCII
    /// characters at glyph 95.
    ///
    /// The sprite ids of the menu font of `bil.sty` were read from a STY
    /// viewer: the `E` of font 6 is the sprite `font/615` (the virtual
    /// palette `sprite/1981`), the `Â` is `font/676` (`sprite/2042`).
    #[test]
    fn the_accented_characters_follow_the_ascii_ones() {
        let data =
            std::fs::read(crate::test_data::data_file("bil.sty")).expect("bil.sty should exist");
        let sty = StyFile::parse(&data).expect("bil.sty should parse");

        let font = sty.fonts()[6];
        assert_eq!(font.base, 579);
        assert_eq!(font.size, 144);

        // The sprites a STY viewer showed for the menu font of `bil.sty`.
        for (ch, sprite) in [
            ('!', 1945),
            ('%', 1949),
            ('1', 1961),
            ('E', 1981),
            ('Â', 2042),
        ] {
            assert_eq!(
                sty.font_char_sprite(6, ch),
                Some(sprite),
                "the {ch:?} of font 6 is the sprite {sprite}"
            );
        }

        // The ASCII characters are the code minus 33, the accented ones the
        // character set of the fonts.
        assert_eq!(sty.font_char_glyph(6, 'E'), Some(36));
        assert_eq!(sty.font_char_glyph(6, 'Â'), Some(97));
        assert_eq!(sty.font_char_glyph(6, 'Ö'), Some(112));
        assert_eq!(sty.font_char_glyph(6, 'é'), Some(125));
        assert_eq!(sty.font_char_glyph(6, '¡'), Some(143));

        // The character set is the same in the frontend style.
        let data = std::fs::read(crate::test_data::data_file("fstyle.sty"))
            .expect("fstyle.sty should exist");
        let sty = StyFile::parse(&data).expect("fstyle.sty should parse");
        assert_eq!(sty.font_char_glyph(11, 'Â'), Some(97));
        assert_eq!(sty.font_char_glyph(11, 'Ü'), Some(116));
    }

    /// The codes of the translation files are the codes of the character
    /// set: the German GXT file writes `Ö` as 0x91 and `ü` as 0xac.
    #[test]
    fn the_character_set_of_the_fonts_codes_the_translations() {
        assert_eq!(font_charset_char(0x83), Some('Ä'));
        assert_eq!(font_charset_char(0x91), Some('Ö'));
        assert_eq!(font_charset_char(0x95), Some('Ü'));
        assert_eq!(font_charset_char(0x96), Some('ß'));
        assert_eq!(font_charset_char(0x9a), Some('ä'));
        assert_eq!(font_charset_char(0xa8), Some('ö'));
        assert_eq!(font_charset_char(0xac), Some('ü'));
        assert_eq!(font_charset_char(0x9e), Some('é'));
        assert_eq!(font_charset_char(0xb0), Some('¡'));
        assert_eq!(font_charset_char(0x41), None);

        // Every character of the set is at the glyph of its code minus 33.
        for (ch, glyph) in FONT_CHARSET {
            assert_eq!(font_charset_glyph(*ch), Some(*glyph as usize));
            assert_eq!(font_charset_char(*glyph as u16 + 33), Some(*ch));
        }
    }

    /// The upper case of a character is one character, and `ß` stays `ß`.
    #[test]
    fn the_upper_case_of_a_character_is_one_character() {
        assert_eq!(font_uppercase('a'), 'A');
        assert_eq!(font_uppercase('é'), 'É');
        assert_eq!(font_uppercase('ä'), 'Ä');
        assert_eq!(font_uppercase('ß'), 'ß');
        assert_eq!(font_uppercase('∞'), '∞');
    }

    #[test]
    fn probe_menu_font_colors() {
        let data = std::fs::read(crate::test_data::data_file("fstyle.sty")).expect("fstyle.sty");
        let sty = StyFile::parse(&data).unwrap();
        let pal = sty.extract_palette_data();
        for font in [4usize, 6, 11, 13] {
            for glyph in [0usize, 32] {
                let s = sty.parse_font_glyph(&pal, font, glyph).unwrap();
                let mut colors = std::collections::HashSet::new();
                for p in s.pixels.chunks_exact(4) {
                    if p[3] != 0 {
                        colors.insert((p[0], p[1], p[2], p[3]));
                    }
                }
                println!(
                    "font {font} glyph {glyph} ({}x{}): {} colours {:?}",
                    s.width,
                    s.height,
                    colors.len(),
                    colors.iter().take(6).collect::<Vec<_>>()
                );
            }
        }
    }

    /// The glyphs decode to sprites with the same palette as the rest of
    /// the style file.
    #[test]
    fn a_font_glyph_decodes_to_a_sprite() {
        let data =
            std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
        let sty = StyFile::parse(&data).expect("wil.sty should parse");
        let pal = sty.extract_palette_data();

        let a = sty
            .parse_font_glyph(&pal, 0, sty.font_char_glyph(0, 'A').unwrap())
            .expect("the A of the big font decodes");
        assert!(a.width > 0);
        assert!(a.height > 0);
        assert_eq!(a.pixels.len(), a.width as usize * a.height as usize * 4);
        assert!(
            a.pixels.chunks_exact(4).any(|pixel| pixel[3] != 0),
            "the A has opaque pixels"
        );

        // `!` is the first glyph; it is not empty.
        let bang = sty
            .parse_font_glyph(&pal, 0, 0)
            .expect("the exclamation mark of the big font decodes");
        assert!(
            bang.pixels.chunks_exact(4).any(|pixel| pixel[3] != 0),
            "the exclamation mark has opaque pixels"
        );
    }

    /// The `SPEC` section holds the surface groups of the tiles.
    ///
    /// The engine reads the section as a list of tile groups (`FUN_004c00a0`)
    /// and stores the group of every tile (`FUN_004c0040`); the group 4 is
    /// the water in every style of the game.
    #[test]
    fn the_spec_section_holds_the_surface_groups_of_the_tiles() {
        let data =
            std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
        let sty = StyFile::parse(&data).expect("wil.sty should parse");

        // The groups 2 to 10, in this order.
        let groups = sty.spec_groups();
        assert_eq!(groups.len(), SPEC_GROUP_COUNT);
        assert_eq!(groups[0].len(), 29, "the group 2 of wil");
        assert_eq!(groups[1], vec![260, 259, 676, 675], "the group 3 of wil");

        // The group 4 is the water.
        assert_eq!(
            sty.water_tiles(),
            (608..=619).collect::<Vec<u16>>(),
            "the water of wil"
        );
        assert!(sty.tile_groups.is_water(608));
        assert!(sty.tile_groups.is_water(619));
        assert!(
            !sty.tile_groups.is_water(607),
            "the tile before the water is not water"
        );
        assert!(
            !sty.tile_groups.is_water(620),
            "the tile after the water is not water"
        );
        // The group of a tile of the water is the group 4.
        assert_eq!(sty.tile_groups.group(608), SPEC_WATER_GROUP);
    }

    /// The style of the second city has two more tiles of water.
    #[test]
    fn the_water_of_the_second_city_has_two_more_tiles() {
        let data =
            std::fs::read(crate::test_data::data_file("ste.sty")).expect("ste.sty should exist");
        let sty = StyFile::parse(&data).expect("ste.sty should parse");

        let mut expected = (608..=619).collect::<Vec<u16>>();
        expected.push(670);
        expected.push(671);
        assert_eq!(sty.water_tiles(), expected);
        assert!(sty.tile_groups.is_water(670));
        assert!(sty.tile_groups.is_water(671));
    }

    /// The style of the third city has the same water as the first one.
    #[test]
    fn the_water_of_the_third_city_is_the_water_of_the_first_one() {
        let data =
            std::fs::read(crate::test_data::data_file("bil.sty")).expect("bil.sty should exist");
        let sty = StyFile::parse(&data).expect("bil.sty should parse");

        assert_eq!(
            sty.water_tiles(),
            (608..=619).collect::<Vec<u16>>(),
            "the water of bil"
        );
    }

    /// A style without a `SPEC` section has no groups at all.
    #[test]
    fn a_style_without_a_spec_section_has_no_water() {
        let data = std::fs::read(crate::test_data::data_file("fstyle.sty"))
            .expect("fstyle.sty should exist");
        let sty = StyFile::parse(&data).expect("fstyle.sty should parse");

        assert!(sty.spec_groups().is_empty());
        assert!(sty.water_tiles().is_empty());
        assert!(!sty.tile_groups.is_water(608));
    }

    /// The `OBJI` section gives every map object type its own slice of the
    /// map object sprites (`ObjectDefinitions::CreateMapObjectDefinitions_533300`).
    #[test]
    fn map_object_info_gives_every_type_a_sprite_range() {
        let data =
            std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
        let sty = StyFile::parse(&data).expect("wil.sty should parse");

        let info = sty.map_object_info();
        assert_eq!(info.len(), 24, "the map objects of the shipped style file");
        // The sprite counts add up to the number of map object sprites.
        let total: u32 = info.iter().map(|e| e.sprites as u32).sum();
        let bases = sty.sprite_graphic_bases().expect("SPRB");
        assert_eq!(total as u16, bases[4] - bases[3]);

        // Every type gets its own first sprite, and the ranges follow each
        // other.
        let mut expected = bases[3] as usize;
        for entry in &info {
            assert_eq!(
                sty.map_object_sprite(entry.object_type),
                Some(expected),
                "type {}",
                entry.object_type
            );
            expected += entry.sprites as usize;
        }
        // A type the style file does not know has no sprite.
        assert_eq!(sty.map_object_sprite(200), None);
    }

    /// The `DELX` and the `DELS` sections hold the pictures of the damaged
    /// cars (`DamageAreaFlags::ApplyDamageDeltas_48F820`).
    #[test]
    fn the_deltas_of_the_style_file_are_parsed() {
        let data =
            std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
        let sty = StyFile::parse(&data).expect("wil.sty should parse");

        assert!(
            sty.deltas.sprite_count() > 0,
            "the style file has the deltas of the cars"
        );
        // Every car of the `CARI` section has deltas: the picture of the
        // damaged car is the picture of the car with the deltas drawn over
        // it.
        let bases = sty.sprite_graphic_bases().expect("SPRB");
        let infos = sty.car_info().expect("CARI");
        let mut with_deltas = 0;
        for info in &infos {
            let sprite = info.sprite as u16 + bases[0];
            if let Some(deltas) = sty.deltas.deltas_of(sprite) {
                with_deltas += 1;
                // The deltas 0 to 4 are the five places of the car that
                // can be damaged, the deltas 5 to 20 are the doors and the
                // lights of the car.  The engine walks the bits 0 to 21
                // and uses the mirror images of the deltas 5 to 14 for
                // the bits 22 to 31
                // (`DamageAreaFlags::ApplyDamageDeltas_48F820`).
                assert!(
                    deltas.len() >= 5,
                    "the car has the deltas of its five damaged places"
                );
                assert!(
                    deltas.len() <= 21,
                    "the car has no more deltas than the engine walks"
                );
            }
        }
        assert_eq!(
            with_deltas, 73,
            "73 of the 83 cars of `wil.sty` have the deltas of their damage"
        );
    }

    /// The picture of a damaged car is the picture of the car with the
    /// deltas drawn over it.
    #[test]
    fn the_deltas_change_the_picture_of_the_car() {
        let data =
            std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
        let sty = StyFile::parse(&data).expect("wil.sty should parse");
        let pal_data = sty.extract_palette_data();

        let bases = sty.sprite_graphic_bases().expect("SPRB");
        let infos = sty.car_info().expect("CARI");
        // The first car that has deltas.
        let info = infos
            .iter()
            .find(|info| {
                let sprite = info.sprite as u16 + bases[0];
                sty.deltas
                    .deltas_of(sprite)
                    .is_some_and(|deltas| !deltas.is_empty())
            })
            .expect("a car with deltas");
        let sprite_index = info.sprite as usize + bases[0] as usize;

        let whole = sty
            .parse_sprite(&pal_data, sprite_index, crate::sty::SpritePalette::Own)
            .expect("the picture of the car");
        // The mask of the front left corner of the car.
        let damaged = sty
            .apply_damage_deltas(
                &pal_data,
                sprite_index,
                1 << 3,
                crate::sty::SpritePalette::Own,
            )
            .expect("the picture of the damaged car");
        assert_eq!(whole.width, damaged.width, "the size is the same");
        assert_eq!(whole.height, damaged.height, "the size is the same");
        assert_ne!(
            whole.pixels, damaged.pixels,
            "the delta changes the picture of the car"
        );
    }

    #[test]
    fn test_parse_wil_sty() {
        let data =
            std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
        let sty = StyFile::parse(&data).expect("wil.sty should parse");

        assert_eq!(sty.version, 700);
        assert!(!sty.sections.is_empty());

        // Check for expected sections
        let section_types: Vec<[u8; 4]> = sty.sections.iter().map(|s| s.section_type).collect();
        assert!(section_types.contains(&b"TILE"), "Should have TILE section");
        assert!(section_types.contains(&b"PPAL"), "Should have PPAL section");
        assert!(section_types.contains(&b"PALX"), "Should have PALX section");

        // TILE section should be large (tile graphics)
        if let Some(tile_sec) = sty.get_section(b"TILE") {
            assert!(
                tile_sec.data.len() > 1_000_000,
                "TILE section should be large"
            );
        }
    }

    #[test]
    fn test_parse_ste_sty() {
        let data =
            std::fs::read(crate::test_data::data_file("ste.sty")).expect("ste.sty should exist");
        let sty = StyFile::parse(&data).expect("ste.sty should parse");

        assert_eq!(sty.version, 700);
        assert!(sty.get_section(b"TILE").is_some());
    }

    #[test]
    fn test_parse_bil_sty() {
        let data =
            std::fs::read(crate::test_data::data_file("bil.sty")).expect("bil.sty should exist");
        let sty = StyFile::parse(&data).expect("bil.sty should parse");

        assert_eq!(sty.version, 700);
        assert!(sty.get_section(b"TILE").is_some());
    }

    #[test]
    fn test_parse_tiles() {
        let data =
            std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
        let sty = StyFile::parse(&data).expect("wil.sty should parse");

        // Get palette data from PALX/PPAL/PALB
        let pal_data = sty
            .extract_palette_data()
            .expect("Should extract palette data");

        // Parse tiles
        let tiles = sty
            .parse_tiles(&Some(pal_data))
            .expect("Should parse tiles");
        assert_eq!(tiles.len(), 992, "Should have 992 tiles");

        // Check first tile has non-zero pixels
        let tile0 = &tiles[0];
        assert_eq!(tile0.width, 64);
        assert_eq!(tile0.height, 64);
        assert_eq!(tile0.pixels.len(), 64 * 64 * 4);
        let non_zero: usize = tile0.pixels.iter().step_by(4).filter(|&&a| a > 0).count();
        assert!(non_zero > 0, "Tile 0 should have non-zero alpha pixels");
    }

    #[test]
    fn test_parse_tiles_ste() {
        let data =
            std::fs::read(crate::test_data::data_file("ste.sty")).expect("ste.sty should exist");
        let sty = StyFile::parse(&data).expect("ste.sty should parse");
        let pal_data = sty
            .extract_palette_data()
            .expect("Should extract palette data");
        let tiles = sty
            .parse_tiles(&Some(pal_data))
            .expect("Should parse tiles");
        assert_eq!(tiles.len(), 992);
    }

    #[test]
    fn test_parse_tiles_bil() {
        let data =
            std::fs::read(crate::test_data::data_file("bil.sty")).expect("bil.sty should exist");
        let sty = StyFile::parse(&data).expect("bil.sty should parse");
        let pal_data = sty
            .extract_palette_data()
            .expect("Should extract palette data");
        let tiles = sty
            .parse_tiles(&Some(pal_data))
            .expect("Should parse tiles");
        assert_eq!(tiles.len(), 992);
    }

    #[test]
    fn test_palette_bases_are_cumulative() {
        let data =
            std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
        let sty = StyFile::parse(&data).expect("wil.sty should parse");
        let pal = sty.extract_palette_data().expect("palette data");

        // PALB stores counts (992 tile palettes, 2089 sprite palettes...).
        // Bases are cumulative sums, so tiles start at 0 and sprites at 992.
        assert_eq!(pal.tile_base, 0, "tile palette base must be 0");
        assert_eq!(
            pal.sprite_base, 992,
            "sprite base = number of tile palettes"
        );
        assert_eq!(pal.car_remap_base, 3081, "car remap base");
        assert_eq!(pal.ped_remap_base, 3118, "ped remap base");
    }

    #[test]
    fn test_sprite_graphic_bases() {
        let data =
            std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
        let sty = StyFile::parse(&data).expect("wil.sty should parse");

        // SPRB counts (77 car, 474 ped, 552 code object, ...) become the
        // cumulative SPRX bases used by gtx_0x106C::GetSpriteTrueIndex.
        assert_eq!(
            sty.sprite_graphic_bases(),
            Some([0, 77, 551, 1103, 1193, 1366])
        );
        assert_eq!(sty.sprite_index_count(), 2089);
    }

    #[test]
    fn test_parse_ped_sprites() {
        let data =
            std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
        let sty = StyFile::parse(&data).expect("wil.sty should parse");
        let pal = sty.extract_palette_data();

        let bases = sty.sprite_graphic_bases().expect("SPRB");
        let ped_base = bases[1] as usize;

        // Player standing sprite: character graphic base 158 + standing
        // offset 53 + frame 0 = local ped 211 (global SPRX 288).
        let standing = sty
            .parse_sprite(&pal, ped_base + 211, SpritePalette::PedRemap(25))
            .expect("ped/211 should decode");
        assert_eq!((standing.width, standing.height), (18, 16));
        assert_eq!(standing.pixels.len(), 18 * 16 * 4);
        assert!(
            standing.pixels.iter().skip(3).step_by(4).any(|&a| a == 255),
            "standing sprite should have opaque pixels"
        );

        // The user-visible "ped/280" sprite (global 357) is the stationary
        // punch animation frame 7: character base 158 + 115 + 7.
        let punch = sty
            .parse_sprite(&pal, ped_base + 280, SpritePalette::PedRemap(25))
            .expect("ped/280 should decode");
        assert_eq!((punch.width, punch.height), (20, 16));
        assert_ne!(punch.pixels, standing.pixels);
    }

    /// The car models of the parking lot of the first level use different
    /// sprites.
    ///
    /// The `CARI` section holds 83 car models but only 77 car sprites, so
    /// the engine's `BuildCarInfoContainer_5AA9A0` counts the sprite bytes
    /// into a running sprite number.  The parking lot around x 88, y 130 has
    /// the models 13, 36, 50 and 65 - they must not share one sprite.
    #[test]
    fn the_car_models_use_different_sprites() {
        let data =
            std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
        let sty = StyFile::parse(&data).expect("wil.sty should parse");
        let pal = sty.extract_palette_data();

        // The cumulative sprite numbers of the engine's counting scheme.
        let info = sty.car_info().expect("CARI");
        let sprite_of = |model: u8| info.iter().find(|e| e.model == model).unwrap().sprite;
        assert_eq!(sprite_of(0), 0);
        assert_eq!(sprite_of(13), 12);
        assert_eq!(sprite_of(18), 16);
        assert_eq!(sprite_of(36), 31);
        assert_eq!(sprite_of(50), 44);
        assert_eq!(sprite_of(65), 59);
        // The highest number is the last car sprite of the style file
        // (`SPRB` says 77 car sprites).
        assert_eq!(info.iter().map(|e| e.sprite).max(), Some(76));

        // The parking lot models get four different sprites...
        let models = [13u8, 36, 50, 65];
        let indices: Vec<usize> = models
            .iter()
            .map(|model| sty.car_sprite(*model).expect("car sprite"))
            .collect();
        assert_eq!(indices, vec![12, 31, 44, 59]);
        let mut sorted = indices.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), 4, "the car models must not share a sprite");

        // ...and four different pictures.
        let sprites: Vec<StySprite> = models
            .iter()
            .map(|model| {
                sty.parse_sprite(
                    &pal,
                    sty.car_sprite(*model).expect("car sprite"),
                    SpritePalette::CarRemap(3),
                )
                .expect("car sprite should decode")
            })
            .collect();
        for i in 0..sprites.len() {
            for j in (i + 1)..sprites.len() {
                assert_ne!(
                    sprites[i].pixels, sprites[j].pixels,
                    "the car models {} and {} must look different",
                    models[i], models[j]
                );
            }
        }
        // The container (model 65) is the long one.
        assert!(sprites[3].height > sprites[0].height);
    }

    #[test]
    fn test_physical_palettes_are_column_major() {
        let data =
            std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
        let sty = StyFile::parse(&data).expect("wil.sty should parse");
        let pal = sty.extract_palette_data().expect("palette data");

        // Tile 872 maps to a grey ramp. With palette-major (wrong) layout the
        // same indices resolve to unrelated colours.
        assert_eq!(pal.phys_palette[872], 26);
        let colors = StyFile::get_tile_palette(&Some(pal), 872);
        for (i, c) in colors.iter().enumerate().take(8).skip(1) {
            let spread = (*c.iter().max().unwrap() as i32) - (*c.iter().min().unwrap() as i32);
            assert!(
                spread <= 4,
                "colour {i} of tile 872 palette should be grey, got {c:?}"
            );
        }
    }

    #[test]
    fn test_tiles_are_paged() {
        let data =
            std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
        let sty = StyFile::parse(&data).expect("wil.sty should parse");
        let pal = sty.extract_palette_data();

        // Each 64K page is a 256x256 image holding 4x4 tiles. Tile 1 starts at
        // byte 64 of page 0 (not at byte 4096), and its second row is 256 bytes
        // further along, not 64.
        let tile_data = &sty.get_section(b"TILE").expect("TILE").data;
        let tiles = sty.parse_tiles(&pal).expect("parse tiles");
        for y in [0usize, 1, 17, 63] {
            let raw = tile_data[y * 256 + 64];
            let alpha = tiles[1].pixels[(y * 64) * 4 + 3];
            assert_eq!(alpha, if raw == 0 { 0 } else { 255 }, "row {y} of tile 1");
        }
    }

    #[test]
    fn test_section_sizes() {
        let data = std::fs::read(crate::test_data::data_file("fstyle.sty"))
            .expect("fstyle.sty should exist");
        let sty = StyFile::parse(&data).expect("fstyle.sty should parse");

        // PALX should be 32768 bytes
        if let Some(palx) = sty.get_section(b"PALX") {
            assert_eq!(palx.data.len(), 32768);
        }

        // SPRB should be 12 bytes
        if let Some(sprb) = sty.get_section(b"SPRB") {
            assert_eq!(sprb.data.len(), 12);
        }

        // PALB should be 16 bytes
        if let Some(palb) = sty.get_section(b"PALB") {
            assert_eq!(palb.data.len(), 16);
        }
    }

    #[test]
    fn test_invalid_file() {
        let result = StyFile::parse(b"Not a STY file");
        assert!(result.is_err());
    }

    #[test]
    fn test_too_short_file() {
        let result = StyFile::parse(b"GBST");
        assert!(result.is_err());
    }
}

/// The deltas of the sprites of a style file (`DELX` and `DELS`).
///
/// The engine loads the two sections of the style file
/// (`gtx_0x106C::load_delta_index_5AAD80` and
/// `gtx_0x106C::load_delta_store_5AADD0`):
///
/// * the `DELX` section is the index: every record names the sprite, the
///   number of its deltas and the length of the data of every delta;
/// * the `DELS` section holds the data of the deltas: every delta is a
///   series of runs, and every run is an offset, a length and the bytes
///   of the run.
///
/// A delta writes palette indices over the picture of a sprite.  The deltas
/// of the cars are the pictures of the damaged car: the dents, the broken
/// lights and the broken doors are drawn over the picture of the car
/// (`DamageAreaFlags::ApplyDamageDeltas_48F820`, reG2
/// `Source/sprite.cpp:355`).
#[derive(Debug, Clone, Default)]
pub struct DeltaStore {
    /// The deltas of every sprite that has deltas: the number of the
    /// sprite and its deltas.
    entries: Vec<(u16, Vec<SpriteDelta>)>,
}

/// The deltas of one sprite (`sprite_deltas`).
#[derive(Debug, Clone, Default)]
pub struct SpriteDelta {
    /// The runs of the delta (`delta_store_entry`).
    pub runs: Vec<DeltaRun>,
}

/// One run of a delta: the bytes that are written over the picture.
#[derive(Debug, Clone, Default)]
pub struct DeltaRun {
    /// The offset from the end of the previous run (`mOffset`).
    pub offset: u16,
    /// The number of bytes (`mLen`).
    pub len: u8,
    /// The bytes: the palette indices of the picture.
    pub data: Vec<u8>,
}

/// The stride of the pixel buffer of a sprite.
///
/// The engine stores the pixels of a sprite with a stride of 256 bytes
/// (`sprite_index::CopyPixels_5ABB00`, reG2 `Source/gtx_0x106C.cpp:1303`),
/// and the deltas of the style file use that layout.
pub const SPRITE_PAGE_STRIDE: usize = 256;

impl DeltaStore {
    /// Parse the `DELX` and the `DELS` sections of a style file.
    ///
    /// `gtx_0x106C::load_delta_index_5AAD80` reads the index and
    /// `gtx_0x106C::load_delta_store_5AADD0` reads the data; the rebuild
    /// reads both at once and keeps the data of every delta with it.
    pub fn parse(delx: &[u8], dels: &[u8]) -> DeltaStore {
        let mut entries = Vec::new();
        let mut store = 0usize;
        let mut off = 0usize;
        while off + 4 <= delx.len() {
            let sprite = u16::from_le_bytes([delx[off], delx[off + 1]]);
            let count = delx[off + 2] as usize;
            // The lengths of the deltas of the sprite.
            let mut lengths = Vec::with_capacity(count);
            for index in 0..count {
                let at = off + 4 + 2 * index;
                if at + 2 > delx.len() {
                    break;
                }
                lengths.push(u16::from_le_bytes([delx[at], delx[at + 1]]) as usize);
            }
            let mut deltas = Vec::with_capacity(lengths.len());
            for length in lengths {
                // The data of the delta: the runs until the length of the
                // delta is used up.
                let mut runs = Vec::new();
                let mut used = 0usize;
                while used < length {
                    if store + 3 > dels.len() {
                        break;
                    }
                    let offset = u16::from_le_bytes([dels[store], dels[store + 1]]);
                    let len = dels[store + 2] as usize;
                    if store + 3 + len > dels.len() {
                        break;
                    }
                    runs.push(DeltaRun {
                        offset,
                        len: len as u8,
                        data: dels[store + 3..store + 3 + len].to_vec(),
                    });
                    store += 3 + len;
                    used += 3 + len;
                }
                deltas.push(SpriteDelta { runs });
            }
            entries.push((sprite, deltas));
            off += 4 + 2 * count;
        }
        DeltaStore { entries }
    }

    /// The deltas of a sprite.
    pub fn deltas_of(&self, sprite: u16) -> Option<&[SpriteDelta]> {
        self.entries
            .iter()
            .find(|(index, _)| *index == sprite)
            .map(|(_, deltas)| deltas.as_slice())
    }

    /// The number of sprites that have deltas.
    pub fn sprite_count(&self) -> usize {
        self.entries.len()
    }
}

impl SpriteDelta {
    /// `sprite_delta::ApplyToPixels_5ABA00` (reG2
    /// `Source/gtx_0x106C.cpp:1175`).
    ///
    /// The runs are written over the picture: the offset of a run is the
    /// distance from the end of the previous run.
    pub fn apply(&self, buffer: &mut [u8]) {
        let mut pos = 0usize;
        for run in &self.runs {
            pos += run.offset as usize;
            let end = (pos + run.len as usize).min(buffer.len());
            if pos < end {
                buffer[pos..end].copy_from_slice(&run.data[..end - pos]);
            }
            pos += run.len as usize;
        }
    }

    /// `sprite_delta::ApplyMirroredToPixels_5ABA40` (reG2
    /// `Source/gtx_0x106C.cpp:1219`).
    ///
    /// The runs are written over the picture from right to left: the deltas
    /// of the other side of the car are the mirror images of the deltas of
    /// the first side.
    pub fn apply_mirrored(&self, buffer: &mut [u8], width: usize) {
        // The engine starts at the last pixel of the first row.
        let mut dst = width as i64 - 1;
        for run in &self.runs {
            let offset = run.offset as u32;
            let column = (offset & 0xFF) << 1;
            dst += offset as i64;
            dst -= column as i64;
            if column >= 0x100 {
                // The run wraps around the end of the row.
                dst += 0x200;
            }
            for byte in &run.data {
                if dst >= 0 && (dst as usize) < buffer.len() {
                    buffer[dst as usize] = *byte;
                }
                dst -= 1;
            }
        }
    }
}
