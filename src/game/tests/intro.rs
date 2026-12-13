//! The tests of the intro movies and the credits of the original.

use super::common::*;
use crate::game::credits::CreditsColor;
use crate::game::*;

#[test]
fn credits_roll_starts_below_screen_and_only_finishes_after_scrolling() {
    // The roll must not be considered finished on the first frame, or the
    // game would exit before a single line is ever drawn.
    assert!(!credits_finished(0.0, 35.0 * CREDITS_LINE_HEIGHT, 480.0));

    // The first line starts just below the bottom edge of the viewport.
    assert_eq!(
        credits_first_line_y(0.0, 480.0),
        480.0 + CREDITS_LINE_HEIGHT
    );

    // After roughly one line height it is visible on screen.
    let y = credits_first_line_y(CREDITS_LINE_HEIGHT, 480.0);
    assert_eq!(y, 480.0);

    // It finishes only once the whole roll has passed above the top.
    let roll_height = 35.0 * CREDITS_LINE_HEIGHT;
    let end = 480.0 + CREDITS_LINE_HEIGHT + roll_height;
    assert!(!credits_finished(end - 1.0, roll_height, 480.0));
    assert!(credits_finished(end + 1.0, roll_height, 480.0));
}

#[test]
fn the_intro_movie_fills_the_window_keeping_its_aspect_ratio() {
    let movie = egui::vec2(640.0, 480.0);

    // A window with the same aspect ratio is filled exactly.
    let size = movie_display_size(movie, egui::vec2(640.0, 480.0));
    assert_eq!(size, movie);

    // A wider window: the movie grows until it hits the height, so the
    // aspect ratio is kept and the bars are on the sides.
    let size = movie_display_size(movie, egui::vec2(1280.0, 480.0));
    assert_eq!(size.y, 480.0);
    assert_eq!(size.x, 640.0);

    // A taller window: the movie grows until it hits the width.
    let size = movie_display_size(movie, egui::vec2(640.0, 960.0));
    assert_eq!(size.x, 640.0);
    assert_eq!(size.y, 480.0);

    // Maximising a 4:3 window makes the movie bigger while keeping the
    // 4:3 shape.
    let size = movie_display_size(movie, egui::vec2(1920.0, 1080.0));
    assert_eq!(size.x, 1440.0);
    assert_eq!(size.y, 1080.0);
    let ratio = size.x / size.y;
    assert!((ratio - 4.0 / 3.0).abs() < 0.001, "aspect ratio changed");

    // Shrinking the window shrinks the movie.
    let size = movie_display_size(movie, egui::vec2(320.0, 240.0));
    assert_eq!(size, egui::vec2(320.0, 240.0));
}

/// The original movie of the game is the Bink movie, not the converted copy.
///
/// The original game plays `data\movie\intro.bik` with the Bink decoder of
/// Windows; ffmpeg decodes it as well, so the rebuild does not need the
/// converted MP4 copy.
#[test]
fn the_intro_movie_of_the_install_is_the_bink_movie() {
    let paths = intro_movie_paths(&game_root());
    assert!(!paths.is_empty(), "the install has a movie in data/movie");
    let path = &paths[paths.len() - 1];
    assert!(
        path.ends_with("movie/intro.bik"),
        "the original movie is used: {}",
        path.display()
    );
    assert!(path.exists(), "missing {}", path.display());
}

/// The movies of the original game are played in order.
///
/// The original game plays `preintro.bik` before the intro movie.  The
/// converted copy of the intro is only used when the original is not there.
#[test]
fn the_intro_movies_are_played_in_order() {
    let base = std::env::temp_dir().join(format!("gta2-movie-{}", std::process::id()));
    let folder = base.join("data/movie");
    std::fs::create_dir_all(&folder).expect("the movie folder");
    let preintro = folder.join("preintro.bik");
    let bik = folder.join("intro.bik");
    let mp4 = folder.join("intro.mp4");

    // Neither of them: there is no movie.
    assert!(intro_movie_paths(&base).is_empty());

    // Only the converted copy: it is used.
    std::fs::write(&mp4, b"not a movie").expect("the mp4");
    assert_eq!(intro_movie_paths(&base), vec![mp4.clone()]);

    // The original: it wins over the converted copy.
    std::fs::write(&bik, b"not a movie either").expect("the bik");
    assert_eq!(intro_movie_paths(&base), vec![bik.clone()]);

    // The pre-intro of the original game comes first.
    std::fs::write(&preintro, b"not a movie either").expect("the preintro");
    assert_eq!(
        intro_movie_paths(&base),
        vec![preintro.clone(), bik.clone()]
    );

    let _ = std::fs::remove_dir_all(&base);
}

/// The movies of the original game are played one after the other.
///
/// The original game plays `preintro.bik` before the intro movie.  The test
/// makes two short movies and plays them.
#[test]
fn the_intro_movies_are_played_one_after_the_other() {
    if Command::new(find_ffmpeg())
        .arg("-version")
        .output()
        .is_err()
    {
        // No ffmpeg: the game skips the movie as well.
        return;
    }
    let base = std::env::temp_dir().join(format!("gta2-movies-{}", std::process::id()));
    let folder = base.join("data/movie");
    std::fs::create_dir_all(&folder).expect("the movie folder");
    // A short movie: a black picture of half a second.
    let source = base.join("black.mp4");
    let made = Command::new(find_ffmpeg())
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=64x64:d=0.5",
            "-r",
            "15",
            "-pix_fmt",
            "yuv420p",
            "-y",
        ])
        .arg(&source)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !made {
        let _ = std::fs::remove_dir_all(&base);
        return;
    }
    std::fs::copy(&source, folder.join("preintro.bik")).expect("the preintro");
    std::fs::copy(&source, folder.join("intro.bik")).expect("the intro");

    let mut app = test_app();
    app.game_root = base.clone();
    assert!(app.movie_start(), "the movie starts");
    assert_eq!(app.movie.movie_index, 0, "the pre-intro is played first");
    // Play the movies.
    let deadline = Instant::now() + std::time::Duration::from_secs(30);
    while !app.movie_update() && Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(!app.movie.playing, "the movies are over");
    assert_eq!(app.movie.movie_index, 2, "both movies were played");
    let _ = std::fs::remove_dir_all(&base);
}

/// The frames of the movie keep the frame rate of the movie.
///
/// The picture and the sound of the movie have to stay in step, so the
/// frames are shown at the frame rate of the movie, measured from the
/// moment it started.
#[test]
fn the_frames_of_the_movie_keep_its_frame_rate() {
    let start = Instant::now();
    // The movie of the original game has 15 frames per second.
    let fps: f64 = 14.984;
    let first = movie_frame_time(start, 0, fps as f32);
    assert_eq!(first, start, "the first frame is shown at once");
    let step = (movie_frame_time(start, 1, fps as f32) - first).as_secs_f64();
    assert!(
        (step - 1.0 / fps).abs() < 0.0001,
        "the frames are 1/{fps} s apart: {step}"
    );
    // The tenth frame is ten steps after the first one.
    let tenth = (movie_frame_time(start, 10, fps as f32) - first).as_secs_f64();
    assert!(
        (tenth - 10.0 * step).abs() < 0.001,
        "the frames keep their distance: {tenth}"
    );
}

/// The Bink movie of the original game is decoded by ffmpeg.
///
/// The movie is 640x480 with 15 frames per second, like the original.  The
/// test needs ffmpeg and ffprobe; without them the game skips the movie, so
/// the test is skipped as well.
#[test]
fn the_intro_movie_of_the_game_is_decoded_by_ffmpeg() {
    if Command::new(find_ffprobe())
        .arg("-version")
        .output()
        .is_err()
    {
        // No ffprobe: the game cannot find the size of the movie either.
        return;
    }
    let path = intro_movie_of_the_install();
    if !path.exists() {
        return;
    }
    let (width, height) = probe_movie_size(&path);
    assert_eq!((width, height), (640, 480), "the original movie is 640x480");
    let fps = probe_movie_fps(&path);
    assert!(
        (fps - 14.984).abs() < 0.02,
        "the movie has 15 frames per second: {fps}"
    );

    // Decode the first frames of the movie.
    let mut child = match Command::new(find_ffmpeg())
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-i",
            &path.to_string_lossy(),
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "pipe:1",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        // Without ffmpeg the game skips the movie, so there is nothing to
        // test.
        Err(_) => return,
    };
    let mut buf = vec![0u8; (width * height * 4) as usize];
    let mut frames = 0;
    let mut lit = false;
    for _ in 0..20 {
        if child
            .stdout
            .as_mut()
            .expect("the pipe of ffmpeg")
            .read_exact(&mut buf)
            .is_err()
        {
            break;
        }
        frames += 1;
        // The movie fades in from black, so one of the frames has a pixel
        // that is not black.
        if buf
            .chunks(4)
            .any(|px| px[0] > 32 || px[1] > 32 || px[2] > 32)
        {
            lit = true;
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(frames, 20, "the frames are decoded");
    assert!(lit, "the movie has a picture");
}

/// The frames of the movie can be read in real time.
///
/// The frames have to be read faster than they are shown, or the picture
/// stutters.  The test reads the first second of the real movie the way the
/// game does.
#[test]
fn the_frames_of_the_movie_are_read_in_real_time() {
    if Command::new(find_ffprobe())
        .arg("-version")
        .output()
        .is_err()
    {
        return;
    }
    let path = intro_movie_of_the_install();
    if !path.exists() {
        return;
    }
    let (width, height) = probe_movie_size(&path);
    let fps = probe_movie_fps(&path);
    let mut child = match Command::new(find_ffmpeg())
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-i",
            &path.to_string_lossy(),
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "pipe:1",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => return,
    };
    let mut buf = vec![0u8; (width * height * 4) as usize];
    let started = Instant::now();
    // The frames of the first second of the movie.
    let count = fps.round() as u64;
    for frame in 0..count {
        // The game waits for the frame that is due.
        let due = movie_frame_time(started, frame, fps);
        while Instant::now() < due {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let read = child
            .stdout
            .as_mut()
            .expect("the pipe of ffmpeg")
            .read_exact(&mut buf);
        assert!(read.is_ok(), "the frame {frame} is decoded");
    }
    let elapsed = started.elapsed().as_secs_f64();
    let _ = child.kill();
    let _ = child.wait();
    // The last frame of the second is due at (count - 1) / fps.
    let expected = (count - 1) as f64 / fps as f64;
    assert!(
        elapsed < expected + 0.2,
        "the frames are read in time: {elapsed} s instead of {expected} s"
    );
}

#[test]
fn credits_roll_quits_on_any_fresh_input() {
    use egui::{Event, InputState, Key, Modifiers, PointerButton, Pos2};

    let mut input = InputState::default();
    assert!(!skip_pressed(&input), "no input must not quit");

    // Any key press quits the roll.
    input.events = vec![Event::Key {
        key: Key::Space,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    }];
    assert!(skip_pressed(&input));

    // Auto-repeat from a key held down before the roll started must not
    // skip it (e.g. Enter still held from the in-game quit confirmation).
    input.events = vec![Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: true,
        modifiers: Modifiers::default(),
    }];
    assert!(!skip_pressed(&input));

    // A mouse button also quits.
    input.events = vec![Event::PointerButton {
        pos: Pos2::ZERO,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::default(),
    }];
    assert!(skip_pressed(&input));
}

/// The roll of the credits is read from the GXT file and has the colours
/// the original game gives it.
#[test]
fn credits_data_has_the_colors_and_the_text_of_the_original() {
    let app = test_app_with_gxt();
    let lines = app.credits_data();
    assert!(lines.len() > 20, "the roll is too short: {}", lines.len());
    // The name of the game is cyan in the original.
    assert!(lines
        .iter()
        .any(|line| line.color == CreditsColor::Cyan && line.text == "GTA2"));
    // The names of the team are blue.
    assert!(lines
        .iter()
        .any(|line| line.color == CreditsColor::Blue && line.text == "KEITH HAMILTON"));
    // The headings of the sections are white.
    assert!(lines
        .iter()
        .any(|line| line.color == CreditsColor::White && line.text == "LEAD PROGRAMMER"));
    assert!(lines.iter().any(|line| line.text.contains("1999")));
}

/// The roll of the credits starts right away.
///
/// The entry `credits` of the GXT file begins with twenty empty lines, but
/// the engine never uses the space that is stored above the first line of the
/// roll: the first line appears at the bottom of the screen at once.
#[test]
fn the_credits_roll_starts_without_a_leading_gap() {
    let app = test_app_with_gxt();
    let lines = app.credits_data();
    let first = lines.first().expect("the roll has a first line");
    assert_eq!(
        first.space_before, 0.0,
        "the roll waits for the empty lines at its start"
    );
    assert_eq!(
        first.text, "A",
        "the roll does not start with the first line"
    );
    // The empty lines inside of the roll still take their space.
    assert!(
        lines.iter().any(|line| line.space_before > 0.0),
        "the empty lines of the roll do not take any space"
    );
}

/// The first sentence of the roll is written on several lines.
///
/// The whole sentence is too wide for the black column of `credits.tga`, so
/// the GXT file breaks it up.
#[test]
fn the_first_sentence_of_the_credits_is_broken_into_several_lines() {
    let app = test_app_with_gxt();
    let lines = app.credits_data();
    let start = lines
        .iter()
        .position(|line| line.text == "A")
        .expect("the roll starts with the sentence of Rockstar");
    assert_eq!(
        lines[start..start + 6]
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>(),
        ["A", "ROCKSTAR", "PRODUCTION", "OF A", "DMA DESIGN", "GAME"],
        "the sentence is not written on several lines"
    );
}

/// Every line of the credits roll fits between the artwork.
///
/// The picture of the credits has its artwork on the left (up to `x = 120`)
/// and on the right (from `x = 520`); the lines are centred in the black
/// column between them, so a wider line runs over the artwork.
#[test]
fn the_credits_lines_fit_between_the_artwork() {
    use crate::sty_font::{ColorMode, TextStyle};

    let root = game_root();
    let mut font = load_menu_font(&root).expect("the font of the style file");
    let ctx = egui::Context::default();
    // The first frame loads the fonts of egui, which draw the characters
    // the fonts of the style file do not have.
    run_a_frame(&ctx, egui::RawInput::default());

    let app = test_app_with_gxt();
    for line in app.credits_data() {
        if line.text.is_empty() {
            continue;
        }
        // The roll has one font; the colour of a line is the palette the
        // font is drawn with.
        let mut style =
            TextStyle::new(CREDITS_FONT, 1.0, egui::Color32::WHITE, CREDITS_LINE_HEIGHT)
                .with_uppercase(true)
                .with_color_mode(ColorMode::Multiply)
                .with_palette(credits_palette(line.color));
        if let Some(advance) = font.space_advance(CREDITS_FONT) {
            style.space_advance = Some(advance);
        }
        let width = font.measure_text(&ctx, &line.text, &style).x;
        assert!(
            width <= CREDITS_TEXT_WIDTH,
            "the line {:?} is {width} pixels wide, the black column is {CREDITS_TEXT_WIDTH}",
            line.text
        );
    }
}

#[test]
fn credits_roll_paints_visible_text() {
    let mut app = test_app_with_gxt();
    app.credits_lines = app.credits_data();
    // Scroll far enough that the heading and the first names are on screen.
    let (ctx, output) = render_screen(&mut app, |app, ui| app.paint_credits(ui, 850.0));

    let names = texture_names(&ctx, &output);
    assert!(
        names.values().any(|name| name.starts_with("sty_font_")),
        "the credits roll is not drawn with the bitmap font"
    );
    // The roll is drawn with one font of the style file; the colour of a
    // line is the palette the font is drawn with.
    assert!(
        names
            .values()
            .any(|name| name.starts_with(&format!("sty_font_{CREDITS_FONT}_"))),
        "the credits roll does not use the font {CREDITS_FONT} of the style file"
    );
    // The white lines and the blue lines of the roll use two palettes.
    let prefix = format!("sty_font_{CREDITS_FONT}_");
    let palettes: Vec<&String> = names
        .values()
        .filter(|name| name.starts_with(&prefix))
        .collect();
    assert!(
        palettes
            .iter()
            .any(|name| name.ends_with(&format!("pal{}", CREDITS_PALETTE_WHITE))),
        "the white lines of the roll do not use their palette: {palettes:?}"
    );
    assert!(
        palettes
            .iter()
            .any(|name| name.ends_with(&format!("pal{}", CREDITS_PALETTE_BLUE))),
        "the blue lines of the roll do not use their palette: {palettes:?}"
    );
}

/// The red font of the style file belongs to the selected entry of a menu.
///
/// The roll of the credits must not use it: its letters have a blue shadow.
#[test]
fn the_red_font_is_only_used_for_the_selected_menu_entry() {
    let mut app = test_app_with_gxt();
    app.credits_lines = app.credits_data();
    let (ctx, output) = render_screen(&mut app, |app, ui| app.paint_credits(ui, 400.0));

    let names = texture_names(&ctx, &output);
    assert!(
        !names.values().any(|name| name.starts_with("sty_font_12_")),
        "the roll of the credits uses the red font of the style file"
    );
}
