//! The tests of the sound of the game and of the files of the install.

use super::common::*;
use crate::game::*;

#[test]
fn audio_is_found_for_both_game_root_layouts() {
    // The game root may be the GTA2 install (with a "data" folder) or the
    // data folder itself.  Both must resolve to the same tracks.
    let data = data_dir();
    let install_root = data.parent().expect("GTA2 root");

    let via_install = gtaudio_dir(install_root).join("1.wav");
    let via_data = gtaudio_dir(&data).join("1.wav");
    assert!(via_install.exists(), "missing {}", via_install.display());
    assert!(via_data.exists(), "missing {}", via_data.display());
    assert_eq!(via_install, via_data);

    // The same goes for the sound bank of the original game, which holds the
    // sounds of the front end.  The WAV files that were extracted from it
    // are not part of the original game and are not needed any more.
    let bank_via_install = sound_bank_dir(install_root).join("fstyle.sdt");
    let bank_via_data = sound_bank_dir(&data).join("fstyle.sdt");
    assert!(
        bank_via_install.exists(),
        "missing {}",
        bank_via_install.display()
    );
    assert!(
        bank_via_data.exists(),
        "missing {}",
        bank_via_data.display()
    );
    assert_eq!(bank_via_install, bank_via_data);
}

#[test]
fn level_files_are_found_for_both_game_root_layouts() {
    // The level script holds the parked cars, so it must be found in
    // either layout.
    let data = data_dir();
    let install_root = data.parent().expect("GTA2 root");
    for root in [install_root, data.as_path()] {
        for name in ["ste.sty", "ste.gmp", "ste.scr", "e.gxt", "movie/intro.bik"] {
            let path = data_file(root, name);
            assert!(
                path.exists(),
                "missing {} for game root {}",
                path.display(),
                root.display()
            );
        }
    }
}

#[test]
fn closing_the_window_stops_every_audio_child() {
    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(0));
    app.game_root = game_root();

    app.start_menu_music();
    app.start_ambient_music();
    app.start_car_radio();
    assert!(app.menu_music_child.is_some());
    assert!(app.ambient_music_child.is_some());
    assert!(wait_for_car_radio(&mut app));

    // The red close button ends the event loop and eframe calls the
    // `on_exit` hook; no screen transition runs, so the hook itself must
    // stop every external player.
    <GameApp as eframe::App>::on_exit(&mut app, None);

    assert!(app.menu_music_child.is_none(), "menu music must stop");
    assert!(app.ambient_music_child.is_none(), "ambience must stop");
    assert!(app.car_radio.playing().is_none(), "car radio must stop");
    assert!(app.credits_music_child.is_none());
    assert!(app.radio_preview_child.is_none());
    assert!(app.movie.child.is_none());
    assert!(app.movie.audio_child.is_none());
}

/// Every area has a bank of sounds, and the bank is the one of its city.
///
/// The style of an area has the same name as the bank of the sounds of its
/// city (`wil`, `ste` and `bil`), so the style says which bank belongs to
/// the area.  The bonus stages use the bank of the city they belong to.
#[test]
fn every_area_has_a_bank_of_sounds() {
    for (area, bank) in [
        (0usize, Bank::Downtown),
        (1, Bank::Residential),
        (2, Bank::Industrial),
    ] {
        assert_eq!(
            MapSelection::area(area).sound_bank(),
            Some(bank),
            "area {area}"
        );
    }
    // The bonus stages A..=I belong to the three cities in turn.
    for (stage, bank) in (0..9).zip([
        Bank::Downtown,
        Bank::Downtown,
        Bank::Downtown,
        Bank::Residential,
        Bank::Residential,
        Bank::Residential,
        Bank::Industrial,
        Bank::Industrial,
        Bank::Industrial,
    ]) {
        assert_eq!(
            MapSelection::bonus(stage).sound_bank(),
            Some(bank),
            "bonus stage {stage}"
        );
    }
}
