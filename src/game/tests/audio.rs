//! The tests of the sound of the game and of the files of the install.

use super::common::*;
use crate::cars::engine::{EngineSample, EngineSound};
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

/// The engine of the car of the player is silent while the game is paused.
///
/// A menu over the running game pauses the world: the city ambience and the
/// radio of the car stop there too, so the engine of the car stops as well
/// (`MusicTrack::Paused`).  The loop starts again when the player resumes
/// the game.
#[test]
fn the_engine_of_the_car_is_silent_while_the_game_is_paused() {
    let mut app = test_app();
    app.game_root = game_root();

    // The player drives a car: the engine of the car makes a sound.
    let sound = EngineSound {
        sample: EngineSample::Saloon,
        rate: 12000,
        volume: 40,
    };
    app.update_engine_sound(Some(sound));
    assert!(
        app.engine_voice.is_some(),
        "the engine of the car makes a sound"
    );

    // The player opens the menu of the running game: the world is silent.
    app.update_the_music(MusicTrack::Paused);
    assert!(
        app.engine_voice.is_none(),
        "the engine of the car is silent while the game is paused"
    );

    // The player resumes the game: the engine of the car makes a sound again.
    app.update_engine_sound(Some(sound));
    assert!(
        app.engine_voice.is_some(),
        "the engine of the car makes a sound again"
    );
}

/// The engine of the car stops when the player leaves the car.
///
/// The engine of the original game keeps running when the player leaves the
/// car, but the rebuild plays the sound of the engine only while the player
/// drives the car.
#[test]
fn the_engine_of_the_car_stops_when_the_player_leaves_the_car() {
    let mut app = test_app();
    app.game_root = game_root();

    let sound = EngineSound {
        sample: EngineSample::Saloon,
        rate: 12000,
        volume: 40,
    };
    app.update_engine_sound(Some(sound));
    assert!(app.engine_voice.is_some());

    // The player leaves the car: there is no engine sound any more.
    app.update_engine_sound(None);
    assert!(
        app.engine_voice.is_none(),
        "the engine of the car stops when the player leaves the car"
    );
}

/// The horn of the car sounds while the driver holds the special key.
///
/// The horn is a loop: it plays while the driver holds the key and it stops
/// when the key comes up (`Car::HandleSpecialInput_441800`, reG2
/// `Source/Car.cpp:5030`).
#[test]
fn the_horn_of_the_car_sounds_while_the_key_is_held() {
    use crate::cars::horn::{HornSample, HornSound};

    let mut app = test_app();
    app.game_root = game_root();

    let sound = HornSound {
        sample: HornSample::Standard,
        volume: 20,
    };
    app.update_horn_sound(Some(sound));
    assert!(
        app.horn_voice.is_some(),
        "the horn of the car makes a sound"
    );

    // The driver lets go of the key: the horn is silent.
    app.update_horn_sound(None);
    assert!(
        app.horn_voice.is_none(),
        "the horn of the car is silent when the key comes up"
    );
}

/// The siren of the emergency vehicle sounds while its lights are on.
///
/// The siren is a loop: it plays while the emergency lights of the car are
/// on (`sound_obj::HandleSirenActivationSound_4178C0`, reG2
/// `Source/sound_obj.cpp:2377`).
#[test]
fn the_siren_of_the_emergency_vehicle_sounds_while_the_lights_are_on() {
    use crate::cars::horn::{SirenSample, SirenSound};

    let mut app = test_app();
    app.game_root = game_root();

    let sound = SirenSound {
        sample: SirenSample::Normal,
        slow: false,
    };
    app.update_siren_sound(Some(sound));
    assert!(
        app.siren_voice.is_some(),
        "the siren of the emergency vehicle makes a sound"
    );

    // The lights go off: the siren is silent.
    app.update_siren_sound(None);
    assert!(
        app.siren_voice.is_none(),
        "the siren is silent when the lights are off"
    );
}

/// The siren is as loud as the loudest sound of the world.
///
/// `sound_obj::HandleSirenActivationSound_4178C0` (reG2
/// `Source/sound_obj.cpp:2390`): the siren is played with the volume 70,
/// and the mixer of the engine clamps the loudness to 63.  The siren is
/// therefore as loud as the loudest sound of the world - and not louder.
#[test]
fn the_siren_is_as_loud_as_the_loudest_sound_of_the_world() {
    let mut app = test_app();
    // The sound effects are at their loudest.
    app.settings.sfx_vol = 127;

    let gain = app.siren_gain();
    assert!(
        gain <= 1.0,
        "the siren is not louder than the full volume: {gain}"
    );
    assert_eq!(
        gain, 1.0,
        "the siren is as loud as the loudest sound of the world"
    );

    // The sound of the engine of a car at its loudest is the same loudness:
    // the engine plays it with the volume 60 at the top speed
    // (`sound_obj::HandleCarEngineSound_4157C0`).
    let engine = app.car_sound_gain(60);
    assert!(
        engine <= gain,
        "the siren is not quieter than the engine of the car: {engine}"
    );
}

/// The sounds of the world stop while the game is paused.
///
/// The world is silent behind a menu: the loops of the world do not go on,
/// and they come back when the player resumes the game
/// (`MusicTrack::Paused`).
#[test]
fn the_sounds_of_the_world_stop_while_the_game_is_paused() {
    let mut app = test_app();
    app.game_root = game_root();

    // A sound object of the level script next to the player (the kind 3, the
    // night club).
    let mut renderer = renderer_in_car(0);
    renderer.set_script_sounds(&[crate::sounds::SoundObject {
        kind: 3,
        x: 132.5,
        y: 128.5,
        z: 2.0,
        instant: false,
    }]);
    let sounds = vec![(
        0usize,
        crate::renderer::ScriptSoundOfTick {
            entry: 141,
            double_rate: false,
            volume: 50,
        },
    )];
    app.update_script_sounds(&sounds);
    assert_eq!(
        app.script_sound_voices.len(),
        1,
        "the night club of the level makes a sound"
    );

    // The player opens the menu of the running game: the world is silent.
    app.update_the_music(MusicTrack::Paused);
    assert!(
        app.script_sound_voices.is_empty(),
        "the sounds of the world are silent while the game is paused"
    );

    // The player resumes the game: the sounds of the world come back.
    app.update_script_sounds(&sounds);
    assert_eq!(
        app.script_sound_voices.len(),
        1,
        "the sounds of the world come back when the player resumes the game"
    );
}

/// The levels come with the gangs of their zones and the info their script
/// sets.
///
/// `Map_0x370::AllocZones_4DFCA0` gives every gang zone of the map a gang,
/// `ScriptThread::ApplyGangInfo_504830` gives it its remap and its car, and
/// `ScriptThread::Handle_MAP_ZONE_SET_504150` writes the densities and the
/// ratios of the zones of the level.
#[test]
fn the_levels_come_with_their_gangs_and_their_zone_info() {
    // (area, gangs, the zone, the car density, the ped density)
    let cases = [
        (0usize, 3usize, "bank", 0i16, 0i16),
        (1, 5, "s08", 100, 250),
        (2, 4, "B01", 0, 200),
    ];
    for (area, gangs, zone_name, car_density, ped_density) in cases {
        let game_root = game_root();
        let (renderer, map, _) =
            load_map(&game_root, MapSelection::area(area), false).expect("the level loads");
        assert_eq!(
            renderer.gangs().all().len(),
            gangs,
            "area {area}: the gangs of the level"
        );
        // Every gang of the three levels has its info from the script.
        assert!(
            renderer
                .gangs()
                .all()
                .iter()
                .all(|gang| gang.remap != 0 || gang.car_model != 0),
            "area {area}: every gang has its info"
        );
        // The record of the zone: the values of the script are in it.  A bank
        // has no traffic at all, and a zone of the Industrial area has no cars
        // but ten times the share of the gang members.
        let zone_index = map
            .zones
            .iter()
            .position(|zone| zone.name.eq_ignore_ascii_case(zone_name))
            .unwrap_or_else(|| panic!("area {area}: the zone {zone_name}"));
        let record = map.zone_info_indices[zone_index] as usize;
        let info = map.zone_infos[record];
        assert_eq!(
            info.car_density, car_density,
            "area {area}: the car density of {zone_name}"
        );
        assert_eq!(
            info.ped_density, ped_density,
            "area {area}: the ped density of {zone_name}"
        );
    }
}

/// The levels come with the traffic lights of their crossroads.
///
/// `TrafficLights::CreateFromMapZones_5C2A80` gives every zone of the type
/// 2 (`Traffic_light_2`) a light when at least one of its sides has a road:
/// `wil` has seventy-two of the zones, `ste` thirty-three and `bil` eighty.
#[test]
fn the_levels_come_with_their_traffic_lights() {
    for area in 0..3usize {
        let game_root = game_root();
        let (renderer, _, _) =
            load_map(&game_root, MapSelection::area(area), false).expect("the level loads");
        let lights = renderer.traffic_lights();
        assert!(
            !lights.is_empty(),
            "area {area}: the level has traffic lights"
        );
    }
}

/// The levels come with the bus stops of their pavements.
///
/// `PublicTransport::SetupTrainAndBusStops_576890` turns every zone of the
/// type 7 (`Bus_Stop_7`) into a marker on the road next to the pavement:
/// `wil` has six of the zones, `ste` nine and `bil` five.  A zone whose four
/// sides have no road gets no marker.
#[test]
fn the_levels_come_with_their_bus_stops() {
    for area in 0..3usize {
        let game_root = game_root();
        let (renderer, _, _) =
            load_map(&game_root, MapSelection::area(area), false).expect("the level loads");
        let stops = renderer.bus_stops();
        assert!(
            !stops.is_empty(),
            "area {area}: the level has bus stops ({})",
            stops.len()
        );
        // Every marker stands on a road, in the middle of a tile.
        for stop in stops {
            assert!(
                (0.0..256.0).contains(&stop.x) && (0.0..256.0).contains(&stop.y),
                "area {area}: the stop is on the map"
            );
            assert!(
                (1..=4).contains(&stop.direction),
                "area {area}: the stop has a road direction"
            );
        }
    }
}
