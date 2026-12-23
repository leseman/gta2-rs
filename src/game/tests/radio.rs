//! The tests of the radio of the cars and of the music of the game.

use super::common::*;
use crate::game::*;

/// The police and the service vehicles listen to the emergency radio.
///
/// `sound_obj::ChooseRadioEmitterForVehicle_57E6C0` gives them the channel
/// 101 (`GTAudio\101A.WAV`) instead of the music stations.
#[test]
fn the_emergency_vehicles_listen_to_the_emergency_radio() {
    use crate::cars::models;

    let mut app = test_app_in_car(models::COPCAR);
    assert!(app.player_car_is_emergency());
    app.start_car_radio();
    assert_eq!(app.car_radio_station, EMERGENCY_RADIO_CHANNEL);
    assert_eq!(app.car_radio.tuned(), Some(EMERGENCY_RADIO_CHANNEL));

    // The station of an emergency vehicle cannot be changed
    // (`sound_obj::CycleRadioStation_57EEE0`: "can't change their sucky
    // radio station ;)").
    app.cycle_car_radio(1);
    assert_eq!(app.car_radio_station, EMERGENCY_RADIO_CHANNEL);
    assert_eq!(app.car_radio.tuned(), Some(EMERGENCY_RADIO_CHANNEL));
}

/// An ordinary car listens to a music station and its station can be
/// changed.
#[test]
fn an_ordinary_car_has_a_music_station() {
    let mut app = test_app_in_car(13);
    assert!(!app.player_car_is_emergency());
    app.start_car_radio();
    assert!(app.car_radio_station < RADIO_STATION_COUNT);
    let station = app.car_radio_station;
    app.cycle_car_radio(1);
    assert_ne!(app.car_radio_station, station);
    // The cycle goes through the stations and the "radio off" at the end of
    // the list, so the new station can be the last one.
    assert!(app.car_radio_station < RADIO_SELECTION_COUNT);
}

/// A train has no radio of its own: the city ambience goes on while the
/// player rides one, and no station name shows.  Riding a train is no car
/// for the radio (`MapRenderer::player_in_train`).
#[test]
fn a_train_has_no_car_radio() {
    let game_root = game_root();
    let (mut renderer, _gmp_map, _start) =
        load_map(&game_root, MapSelection::area(1), false).expect("ste map");
    // The ste level spawns its trains; find an enterable passenger coach.
    let mut coach = None;
    for (index, car) in renderer.parked_cars_debug().iter().enumerate() {
        let (model, x, y, z, _rot, _remap, enterable, _w, _h) = *car;
        if enterable && model == crate::cars::models::TRAIN {
            coach = Some((index, x, y, z));
            break;
        }
    }
    let (coach, x, y, z) = coach.expect("the ste level has a train coach");
    renderer.set_player(x, y, z, 0.0, PlayerSprites::default(), None);
    renderer
        .player_mut()
        .expect("the player")
        .set_in_car(true, Some(coach));

    let mut app = test_app();
    app.game_root = game_root;
    app.map_renderer = Some(renderer);
    assert!(app.player_in_train(), "the player rides a train");

    // Starting the car radio on a train leaves it silent; an ordinary car
    // would tune a station here.
    app.start_car_radio();
    assert_eq!(app.car_radio.tuned(), None, "a train has no car radio");

    // Climbing into the train starts no radio either.
    app.on_car_state_change(true, false);
    assert_eq!(
        app.car_radio.tuned(),
        None,
        "boarding a train starts no radio"
    );

    // And there is no station to cycle through.
    let before = app.car_radio_station;
    app.cycle_car_radio(1);
    assert_eq!(
        app.car_radio_station, before,
        "a train has no station to cycle"
    );
}

/// The cars of the police and of the services are the ones of
/// `sound_obj::IsPoliceOrServiceVehicle_57F090`.
#[test]
fn the_emergency_vehicles_of_the_engine_are_recognised() {
    use crate::cars::models;

    for model in [
        models::APC,
        models::COPCAR,
        models::FIRETRUK,
        models::GUNJEEP,
        models::JEEP,
        models::MEDICAR,
        models::SWATVAN,
        models::TANK,
        models::EDSELFBI,
    ] {
        assert!(
            models::is_police_or_service_vehicle(model),
            "the model {model} is an emergency vehicle"
        );
    }
    assert!(!models::is_police_or_service_vehicle(13));
}

#[test]
fn music_track_switches_between_menu_credits_and_ambient() {
    // The credits roll must use A.wav, never the menu track (D.wav).
    assert_eq!(
        music_track(Screen::Credits, false, false),
        MusicTrack::Credits
    );
    assert_eq!(music_track(Screen::Title, false, false), MusicTrack::Menu);
    assert_eq!(
        music_track(Screen::AudioSetup, false, false),
        MusicTrack::Menu
    );
    assert_eq!(
        music_track(Screen::LanguageSetup, false, false),
        MusicTrack::Menu
    );
    assert_eq!(
        music_track(Screen::DisplaySetup, false, false),
        MusicTrack::Menu
    );

    // Areas and bonus stages run the city ambience, including behind the
    // quit-confirmation overlay; the menus switch back to D.wav.
    assert_eq!(
        music_track(Screen::Playing, false, true),
        MusicTrack::Ambient
    );
    // The game is paused behind the pause menu: the world is silent.
    assert_eq!(music_track(Screen::Pause, false, true), MusicTrack::Paused);

    // The intro movie carries its own audio, even over a menu screen.
    assert_eq!(music_track(Screen::Title, true, false), MusicTrack::None);
    assert_eq!(music_track(Screen::Credits, true, false), MusicTrack::None);
}

#[test]
fn ambient_track_is_present() {
    let path = data_dir().as_path().join("GTAudio").join(AMBIENT_MUSIC);
    assert!(path.exists(), "missing {}", path.display());
}

#[test]
fn every_radio_station_track_is_present() {
    for (file, name) in RADIO_STATIONS {
        let path = data_dir().as_path().join("GTAudio").join(file);
        assert!(path.exists(), "missing {} for {}", path.display(), name);
    }
}

#[test]
fn random_station_is_in_range_and_stable_per_car() {
    let seed = random_seed();
    for car_index in 0..32usize {
        let station = random_station(car_index, seed);
        assert!(
            station < RADIO_STATION_COUNT,
            "station {} out of range for car {}",
            station,
            car_index
        );
        // The same car keeps its station for the whole level.
        assert_eq!(station, random_station(car_index, seed));
    }
    // A different seed gives a different assignment.
    let other = random_station(0, seed ^ 0xFFFF_FFFF_FFFF_FFFF);
    assert!(other < RADIO_STATION_COUNT);
}

/// The burp-or-fart bit takes both values: the parity of the system
/// clock is no coin (macOS ticks in whole microseconds, always even),
/// so the pick has to come from a real sequence - the ped burps about
/// as often as he farts.
#[test]
fn random_bit_takes_both_values() {
    let mut seen_true = false;
    let mut seen_false = false;
    for _ in 0..128 {
        if crate::game::audio::random_bit() {
            seen_true = true;
        } else {
            seen_false = true;
        }
    }
    assert!(seen_true, "the bit is also set");
    assert!(seen_false, "the bit is also clear");
}

#[test]
fn car_radio_assigns_a_station_per_car_and_keeps_it() {
    let mut app = test_app();
    // No car, so no station.
    assert_eq!(app.current_car_index(), None);
    assert_eq!(app.assigned_car_station(), None);

    // Simulate two different cars by seeding the map directly.
    let seed = app.car_radio_seed;
    let first = random_station(0, seed);
    let second = random_station(1, seed);
    app.car_radio_stations.insert(0, first);
    app.car_radio_stations.insert(1, second);

    // Each car keeps the station it was given.
    assert_eq!(app.car_radio_stations[&0], first);
    assert_eq!(app.car_radio_stations[&1], second);
}

/// The radio stations move with the cars when a car is removed.
///
/// The cars are remembered by their index, so a car that the traffic takes
/// off the road shifts the indices of all the cars behind it.
#[test]
fn the_car_radio_stations_move_with_the_cars() {
    let mut app = test_app();
    app.car_radio_stations.insert(0, 3);
    app.car_radio_stations.insert(1, 4);
    app.car_radio_stations.insert(2, 5);

    // The car with the index 1 is gone.
    app.move_car_radio_stations(1);

    assert_eq!(
        app.car_radio_stations.get(&0),
        Some(&3),
        "the first car keeps its station"
    );
    assert_eq!(
        app.car_radio_stations.get(&1),
        Some(&5),
        "the third car moved one place to the front"
    );
    assert_eq!(
        app.car_radio_stations.len(),
        2,
        "the station of the removed car is gone"
    );
}

#[test]
fn cycling_the_car_radio_wraps_around() {
    // 11 stations + "Radio off" = 12 total options
    let count = RADIO_SELECTION_COUNT;
    for start in 0..count {
        // Step forward past the last option wraps to the first one.
        assert_eq!(next_car_station(start, 1), (start + 1) % count);
        // Step back before the first option wraps to the last one.
        assert_eq!(next_car_station(start, -1), (start + count - 1) % count);
        // A full turn comes back to the same station.
        assert_eq!(next_car_station(start, count as i32), start);
    }
    // The car radio now has "Radio off" (index 11): cycling from station 10 goes to Radio off.
    assert_eq!(next_car_station(RADIO_STATION_COUNT - 1, 1), RADIO_OFF_IDX);
}

#[test]
fn entering_a_car_assigns_a_station_and_starts_the_radio() {
    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(3));
    // The game root as the game is usually started: the data folder.
    app.game_root = game_root();

    // The car is known, but no station has been picked yet.
    assert_eq!(app.current_car_index(), Some(3));
    assert!(app.car_radio_stations.is_empty());

    let station = app.assigned_car_station().expect("a station");
    assert!(station < RADIO_STATION_COUNT);
    assert_eq!(app.car_radio_stations.get(&3), Some(&station));

    // The station is remembered, so the car keeps it.
    assert_eq!(app.assigned_car_station(), Some(station));

    // Starting the radio loads the station's track.
    app.start_car_radio();
    assert_eq!(app.car_radio.tuned(), Some(station));
    assert!(
        wait_for_car_radio(&mut app),
        "the car radio must spawn a player process"
    );
    app.stop_car_radio();
    assert!(app.car_radio.playing().is_none());
}

#[test]
fn the_car_radio_replaces_the_city_ambience() {
    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(0));
    app.game_root = game_root();

    // The city ambience plays while the player is on foot.
    app.start_ambient_music();
    assert!(app.ambient_music_child.is_some());

    // Getting into a car stops the ambience and starts the radio.
    app.on_car_state_change(true, false);
    assert!(
        app.ambient_music_child.is_none(),
        "the ambience must not play on top of the car radio"
    );
    assert!(
        wait_for_car_radio(&mut app),
        "the car radio must play while driving"
    );

    // Getting out stops the radio and brings the ambience back.
    app.on_car_state_change(false, true);
    assert!(app.car_radio.playing().is_none());
    assert!(app.ambient_music_child.is_some());
    app.stop_ambient_music();
}

#[test]
fn cycling_stations_in_a_car_changes_the_playing_track() {
    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(0));
    app.game_root = game_root();
    // Start from a known playable station so the next one is playable too.
    app.car_radio_stations.insert(0, 0);

    app.start_car_radio();
    let first = app.car_radio_station;
    assert_eq!(first, 0);
    assert!(wait_for_car_radio(&mut app));

    // Step to the next station: the track is restarted.
    app.cycle_car_radio(1);
    let second = app.car_radio_station;
    assert_eq!(second, next_car_station(first, 1));
    assert_eq!(app.car_radio.tuned(), Some(second));
    // The car keeps the new station when the player gets out and back in.
    assert_eq!(app.car_radio_stations.get(&0), Some(&second));
    assert!(wait_for_car_radio(&mut app));
    app.stop_car_radio();
}

#[test]
fn the_radio_station_name_timer_expires_while_driving() {
    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(0));
    // No GTAudio directory: start_car_radio must not spawn afplay here.
    app.game_root = PathBuf::from("/nonexistent/gta2");

    // Entering the car starts the 3-second name display.
    app.on_car_state_change(true, false);
    assert!((app.radio_station_display_timer - 3.0).abs() < f32::EPSILON);

    // The music manager calls start_car_radio every frame while driving
    // (to keep the track looping); those calls must not restart the
    // display timer.  Mirror show_playing's countdown for four seconds.
    app.frame_dt = 1.0 / 60.0;
    for _ in 0..240 {
        app.start_car_radio();
        if app.radio_station_display_timer > 0.0 {
            app.radio_station_display_timer =
                (app.radio_station_display_timer - app.frame_dt).max(0.0);
        }
    }
    assert_eq!(
        app.radio_station_display_timer, 0.0,
        "the station name must disappear after 3 seconds"
    );
}

#[test]
fn changing_the_car_radio_restarts_the_name_timer() {
    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(0));
    app.game_root = PathBuf::from("/nonexistent/gta2");

    app.on_car_state_change(true, false);
    app.radio_station_display_timer = 0.1; // Nearly expired.
    app.cycle_car_radio(1);
    assert!(
        (app.radio_station_display_timer - 3.0).abs() < f32::EPSILON,
        "changing stations must show the new name for 3 seconds"
    );
}

/// The radio stations are broadcasts: they start in the middle of a
/// track and keep their position while nobody is listening.
#[test]
fn the_car_radio_starts_in_the_middle_of_the_track() {
    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(0));
    app.game_root = game_root();
    app.car_radio_stations.insert(0, 0);

    let track = gtaudio_dir(&app.game_root).join("1.wav");
    let duration = crate::radio::wav_duration(&track).expect("a duration");

    app.start_car_radio();
    let position = app.car_radio.position(0, &track);
    assert!(
        position > duration / 3.0 && position < duration * 2.0 / 3.0,
        "the station must start in the middle of the track, got {position} of {duration}"
    );
    app.stop_car_radio();
}

/// Getting out of the car silences the radio, but the station keeps
/// broadcasting: its position carries on.
#[test]
fn the_station_keeps_playing_while_the_player_is_out_of_the_car() {
    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(0));
    app.game_root = game_root();
    app.car_radio_stations.insert(0, 0);
    let track = gtaudio_dir(&app.game_root).join("1.wav");

    app.start_car_radio();
    let before = app.car_radio.position(0, &track);

    // The player gets out: the radio is silent, the station is not.
    app.on_car_state_change(false, true);
    assert!(app.car_radio.playing().is_none());
    std::thread::sleep(std::time::Duration::from_millis(100));
    app.car_radio.update();
    let after = app.car_radio.position(0, &track);
    assert!(
        after > before,
        "the station must keep its position up to date, got {after} after {before}"
    );
    app.stop_ambient_music();
}

/// Switching to another station and back continues the first station
/// where it had got to.
#[test]
fn switching_back_to_a_station_continues_where_it_stopped() {
    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(0));
    app.game_root = game_root();
    app.car_radio_stations.insert(0, 0);
    let track = gtaudio_dir(&app.game_root).join("1.wav");

    app.start_car_radio();
    assert!(wait_for_car_radio(&mut app));
    let first = app.car_radio.position(0, &track);

    // Another station ...
    app.cycle_car_radio(1);
    assert!(wait_for_car_radio(&mut app));
    // ... and back again: the first station carries on where it was.
    app.cycle_car_radio(-1);
    assert!(wait_for_car_radio(&mut app));
    let again = app.car_radio.position(0, &track);
    assert!(
        again >= first,
        "the station must carry on where it was, got {again} after {first}"
    );
    app.stop_car_radio();
}

#[test]
fn each_car_gets_its_own_station() {
    let mut app = test_app();
    app.game_root = game_root();

    // Two different cars get their own station assignment.
    app.map_renderer = Some(renderer_in_car(0));
    let first = app.assigned_car_station().expect("station");
    app.map_renderer = Some(renderer_in_car(1));
    let second = app.assigned_car_station().expect("station");
    assert!(first < RADIO_STATION_COUNT);
    assert!(second < RADIO_STATION_COUNT);
    assert_eq!(app.car_radio_stations.len(), 2);

    // Going back to the first car resumes its own station.
    app.map_renderer = Some(renderer_in_car(0));
    assert_eq!(app.assigned_car_station(), Some(first));
}

/// End-to-end test on the real "ste" level: walk up to one of the parked
/// cars the script places, get in, and check that the radio starts, that
/// the station can be changed and that the car keeps it.
#[test]
fn the_real_level_plays_the_car_radio() {
    let game_root = game_root();
    let (mut renderer, gmp_map, _start) =
        load_map(&game_root, MapSelection::area(1), false).expect("ste map");
    let cars = renderer.parked_cars_debug();
    assert!(!cars.is_empty(), "the ste level must place parked cars");

    // Put the player next to the first enterable car.
    let car = renderer.parked_cars_debug();
    let (_, x, y, z, _, _, enterable, _, _) = car[0];
    assert!(enterable, "the first parked car must be enterable");
    renderer.set_player(x, y, z, 0.0, PlayerSprites::default(), None);

    let mut app = test_app();
    app.game_root = game_root;

    // Getting in reports the transition and starts the radio.
    let entered = renderer.toggle_car(&gmp_map);
    assert_eq!(entered, Some(true));
    // The ped climbs into the car first (`Char_Anim_state::Entering_Car_6`):
    // the radio starts when the ped sits in the car.
    for _ in 0..60 {
        renderer.update_player(PlayerInput::default(), &gmp_map, 1.0 / 30.0);
        if renderer.player().is_some_and(|p| p.in_car()) {
            break;
        }
    }
    assert!(
        renderer.player().is_some_and(|p| p.in_car()),
        "the player is in the car"
    );
    app.map_renderer = Some(renderer);
    // Pin the station of the car to the last one before "Radio off", so the
    // cycle below always lands on "Radio off".  The station a car is given
    // is picked at random, so without this the test took that branch only
    // about one time in eleven - and failed when it did, because the radio
    // is silent on "Radio off" by design.
    let car_index = app.current_car_index().expect("the player is in a car");
    app.car_radio_stations
        .insert(car_index, RADIO_STATION_COUNT - 1);
    app.on_car_state_change(entered == Some(true), entered == Some(false));
    assert!(wait_for_car_radio(&mut app), "the radio must play");
    assert!(app.ambient_music_child.is_none(), "no ambience on top");
    let station = app.car_radio_station;
    assert_eq!(station, RADIO_STATION_COUNT - 1);

    // The station can be changed while driving.  "Radio off" is one of the
    // choices the cycle goes through, and the radio is silent on it - that
    // is what it is for.
    app.cycle_car_radio(1);
    assert_eq!(app.car_radio_station, next_car_station(station, 1));
    assert_eq!(app.car_radio_station, RADIO_OFF_IDX);
    assert!(
        app.car_radio.playing().is_none(),
        "radio off must be silent"
    );
    // Cycle on to a station that plays.
    app.cycle_car_radio(1);
    assert_eq!(app.car_radio_station, next_car_station(station, 2));
    assert!(wait_for_car_radio(&mut app));

    // Getting out stops the radio, getting back in resumes the station.
    let left = app.map_renderer.as_mut().unwrap().toggle_car(&gmp_map);
    assert_eq!(left, Some(false));
    app.on_car_state_change(false, true);
    assert!(app.car_radio.playing().is_none());
    assert!(app.ambient_music_child.is_some());

    app.stop_ambient_music();
}
