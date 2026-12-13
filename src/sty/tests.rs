//! The tests of the style file.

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
    let data =
        std::fs::read(crate::test_data::data_file("fstyle.sty")).expect("fstyle.sty should exist");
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
    let data =
        std::fs::read(crate::test_data::data_file("fstyle.sty")).expect("fstyle.sty should exist");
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
    let data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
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
    let data = std::fs::read(crate::test_data::data_file("bil.sty")).expect("bil.sty should exist");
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
    let data =
        std::fs::read(crate::test_data::data_file("fstyle.sty")).expect("fstyle.sty should exist");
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
    let data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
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
    let data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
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
    let data = std::fs::read(crate::test_data::data_file("ste.sty")).expect("ste.sty should exist");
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
    let data = std::fs::read(crate::test_data::data_file("bil.sty")).expect("bil.sty should exist");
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
    let data =
        std::fs::read(crate::test_data::data_file("fstyle.sty")).expect("fstyle.sty should exist");
    let sty = StyFile::parse(&data).expect("fstyle.sty should parse");

    assert!(sty.spec_groups().is_empty());
    assert!(sty.water_tiles().is_empty());
    assert!(!sty.tile_groups.is_water(608));
}

/// The `OBJI` section gives every map object type its own slice of the
/// map object sprites (`ObjectDefinitions::CreateMapObjectDefinitions_533300`).
#[test]
fn map_object_info_gives_every_type_a_sprite_range() {
    let data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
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
    let data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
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
    let data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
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
    let data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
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
    let data = std::fs::read(crate::test_data::data_file("ste.sty")).expect("ste.sty should exist");
    let sty = StyFile::parse(&data).expect("ste.sty should parse");

    assert_eq!(sty.version, 700);
    assert!(sty.get_section(b"TILE").is_some());
}

#[test]
fn test_parse_bil_sty() {
    let data = std::fs::read(crate::test_data::data_file("bil.sty")).expect("bil.sty should exist");
    let sty = StyFile::parse(&data).expect("bil.sty should parse");

    assert_eq!(sty.version, 700);
    assert!(sty.get_section(b"TILE").is_some());
}

#[test]
fn test_parse_tiles() {
    let data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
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
    let data = std::fs::read(crate::test_data::data_file("ste.sty")).expect("ste.sty should exist");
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
    let data = std::fs::read(crate::test_data::data_file("bil.sty")).expect("bil.sty should exist");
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
    let data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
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
    let data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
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
    let data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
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
    let data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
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
    let data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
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
    let data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty should exist");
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
    let data =
        std::fs::read(crate::test_data::data_file("fstyle.sty")).expect("fstyle.sty should exist");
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
