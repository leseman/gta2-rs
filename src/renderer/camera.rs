//! The camera of the game (`Camera`).
//!
//! The camera follows the ped or the car of the player.  Its height and its
//! place depend on the speed of the car
//! (`Camera::UpdateFollowCarCamera_4364A0` and
//! `Camera::ApplyCarVelocityCameraOffset_436200`): a car that drives fast is
//! seen from further away, and the camera moves in front of it, so that the
//! player sees the road ahead.  This is the "the quicker you drive, the
//! further away the camera places itself" of the original game.
//!
//! The engine's camera eases towards its target (`Camera::Update_435FF0`
//! with `SmoothApproach_4F7540` and `SmoothApproachClamped_4F75D0`); the
//! rebuild eases the height of the camera and the lead in front of the car,
//! but it puts the camera straight onto the car, so the car of the player
//! does not lag behind the view.

/// The engine's default camera zoom (`kDefaultZoom`, 0x38CC / 16384).
pub(in crate::renderer) const ENGINE_DEFAULT_ZOOM: f32 = 0x38CC as f32 / 16384.0;

/// The window width at which [`ENGINE_DEFAULT_ZOOM`] frames the classic
/// field of view - the 640 pixels of the original game.
///
/// The engine draws the same slice of the city at every resolution and
/// scales the tiles to fill the window (`Camera::UpdateBoundaries_435B90`:
/// the screen scale follows the window width, so the number of tiles on
/// screen stays the same).  The rebuild keeps that framing at 640 pixels
/// and, on a wider window, reveals more of the city instead - see
/// [`adaptive_zoom`].
const DESIGN_VIEW_WIDTH: f32 = 640.0;

/// How many times wider than the classic field of view the camera zooms
/// out at most on a wide window.
///
/// The default cap on the field of view: how many times wider than the
/// classic 640-wide view the automatic field of view may reveal on a wide
/// window.  The player can change it in the Display Setup; it is the
/// default a new camera starts with.
///
/// The cap keeps a very wide (or maximised on a big monitor) window from
/// revealing an endless, sparse city; the pedestrians are capped at
/// [`super::peds::MAX_DUMMY_CHARS`] anyway, so a wider view spreads them
/// thinner rather than adding more.
const MAX_FIELD_OF_VIEW: f32 = 2.5;

/// The zoom that frames the field of view for a window of `screen_width`
/// pixels, keeping the tiles at the size the classic 640-wide view draws
/// them at.
///
/// The visible width of the world is `(cam_height - z) / zoom` tiles
/// (`camera_view_bounds`), and a tile is `screen_width * zoom /
/// (cam_height - z)` pixels wide, so the zoom that holds the tile size at
/// the classic value falls back as the window grows: `zoom =
/// ENGINE_DEFAULT_ZOOM * 640 / screen_width`.  A wider window then shows
/// proportionally more of the city at the classic tile size, instead of
/// enlarging the tiles of the same slice.
///
/// It is capped at `max_field_of_view` times the classic field of view (a
/// window wider than `640 * max_field_of_view` stops revealing more and
/// starts enlarging the tiles again) and never zooms in past the classic
/// zoom (a window narrower than 640 keeps the classic framing).
pub(in crate::renderer) fn adaptive_zoom(screen_width: f32, max_field_of_view: f32) -> f32 {
    if screen_width <= 0.0 {
        return ENGINE_DEFAULT_ZOOM;
    }
    let classic = ENGINE_DEFAULT_ZOOM * DESIGN_VIEW_WIDTH / screen_width;
    classic.clamp(
        ENGINE_DEFAULT_ZOOM / max_field_of_view.max(1.0),
        ENGINE_DEFAULT_ZOOM,
    )
}

/// The camera height above a subject on the street.
///
/// `Camera::UpdateFollowPedCamera_436540` and
/// `Camera::UpdateFollowCarCamera_4364A0` put the camera at
/// `Max(subject_z - 2, 1)`; a subject on the street stands at z = 2, so the
/// camera is at z = 1.
pub(in crate::renderer) const ENGINE_STREET_CAM_Z: f32 = 1.0;

/// The speed of a car above which the camera moves away (`kFpOneAndHalf`).
pub(in crate::renderer) const CAMERA_SPEED_LIMIT: f32 = 1.5;

/// The factor between the speed of the car and the speed of the camera
/// (`kFpSixteen`).
pub(in crate::renderer) const CAMERA_SPEED_SCALE: f32 = 16.0;

/// The distance in front of the car where the camera goes when the car
/// drives straight (`Fix16(180)`).
pub(in crate::renderer) const CAMERA_OFFSET: f32 = 180.0;

/// The distance in front of the car where the camera goes when the car
/// drives diagonally (`Fix16(240)`).
pub(in crate::renderer) const CAMERA_OFFSET_DIAGONAL: f32 = 240.0;

/// The screen scale of the engine (`Camera::mScreenScale.y` = 640 * zoom).
///
/// The engine's offset is a number of pixels, so it is divided by the
/// screen scale to become a number of tiles.
pub(in crate::renderer) const CAMERA_SCREEN_SCALE: f32 = 640.0;

/// The highest height of the camera (`kMaxCamZ`).
pub(in crate::renderer) const CAMERA_MAX_Z: f32 = 14.0;

/// The highest manual height of the camera (`kMaxTgtElevation`).
pub(in crate::renderer) const CAMERA_MAX_ELEVATION: f32 = 20.0;

/// The step of the manual height of the camera (`kFpHalf`).
pub(in crate::renderer) const CAMERA_ELEVATION_STEP: f32 = 0.5;

/// The growth of the speed of the camera per tick (`kFpOne64th`).
const CAMERA_APPROACH_STEP: f32 = 1.0 / 64.0;

/// The growth of the speed of the height of the camera per tick
/// (`kFpOne128th`).
const CAMERA_DEPTH_STEP: f32 = 1.0 / 128.0;

/// The highest speed of the height of the camera (`kFpFiveEighths`).
const CAMERA_DEPTH_MAX_SPEED: f32 = 5.0 / 8.0;

/// The fall of the height of the camera per tick (`kFpOne640th`).
const CAMERA_DEPTH_FALL: f32 = 1.0 / 640.0;

/// The fastest fall of the height of the camera (`kFpFiveSixtyFourths`).
const CAMERA_DEPTH_MAX_FALL: f32 = 5.0 / 64.0;

/// The share of the height of the camera that its speed may be
/// (`kFpThreeSixteenths`).
const CAMERA_SPEED_SHARE: f32 = 3.0 / 16.0;

/// Camera for map viewing, in world-space cell coordinates.
#[derive(Debug, Clone, Copy)]
pub struct MapCamera {
    /// World cell x at the centre of the screen.
    pub center_x: f32,
    /// World cell y at the centre of the screen.
    pub center_y: f32,
    /// Zoom factor (`Camera::mCurPos.mZoom`).
    ///
    /// The engine's default is `kDefaultZoom_6766D4` (0.887451).
    pub zoom: f32,
    /// Camera height (cam_z, `Camera::mCurPos.mZ`).
    ///
    /// The engine follows the ped from `Max(ped_z - 2, 1)`, so a ped on the
    /// street is seen from z = 1.
    pub depth: f32,
    /// The manual height of the camera (`Camera::mTargetElevation`).
    ///
    /// It is added to the height the camera takes from the subject, like
    /// the engine does in `Camera::SetPendingTarget_41E3D0`.
    pub elevation: f32,
    /// The lead of the camera in front of the car.
    ///
    /// The engine's camera eases towards the place of the car; the rebuild
    /// eases this lead, so the car itself stays in the middle of the view.
    lead: (f32, f32),
    /// The speed of the lead (`Camera::mCamVelocity.mX`/`mY`).
    lead_velocity: (f32, f32),
    /// The speed of the height of the camera (`Camera::mCamVelocity.mZ`).
    depth_velocity: f32,
    /// Whether the zoom follows the window width automatically
    /// ([`adaptive_zoom`]).
    ///
    /// A new camera frames the classic field of view at 640 pixels and
    /// zooms out as the window grows, so a wider window reveals more of
    /// the city at the classic tile size.  The first manual zoom (the
    /// `-`/`=` keys, [`MapCamera::manual_zoom`]) takes the zoom over and
    /// turns this off; a new area (a new camera) is automatic again.
    auto_zoom: bool,
    /// The cap of the automatic field of view: how many times wider than
    /// the classic 640-wide view the camera zooms out at most
    /// ([`adaptive_zoom`]).  The Display Setup setting; a new camera starts
    /// at [`MAX_FIELD_OF_VIEW`].
    max_field_of_view: f32,
}

impl Default for MapCamera {
    fn default() -> Self {
        Self::new()
    }
}

impl MapCamera {
    pub fn new() -> Self {
        Self {
            center_x: 128.0,
            center_y: 128.0,
            zoom: ENGINE_DEFAULT_ZOOM,
            depth: ENGINE_STREET_CAM_Z,
            elevation: 0.0,
            lead: (0.0, 0.0),
            lead_velocity: (0.0, 0.0),
            depth_velocity: 0.0,
            auto_zoom: true,
            max_field_of_view: MAX_FIELD_OF_VIEW,
        }
    }

    /// Frame the field of view for a window of `screen_width` pixels while
    /// the camera is automatic ([`adaptive_zoom`]).
    ///
    /// Called on every drawn frame, so the view follows the window as it
    /// is resized; a manual zoom ([`MapCamera::manual_zoom`]) turns the
    /// automatic mode off and the zoom stays where the player put it.
    pub(in crate::renderer) fn apply_auto_zoom(&mut self, screen_width: f32) {
        if self.auto_zoom {
            self.zoom = adaptive_zoom(screen_width, self.max_field_of_view);
        }
    }

    /// Set the cap of the automatic field of view (the Display Setup
    /// setting); it takes effect on the next frame while the camera is
    /// automatic.
    pub(in crate::renderer) fn set_max_field_of_view(&mut self, max: f32) {
        self.max_field_of_view = max.max(1.0);
    }

    /// Zoom by `delta` under the player's hand, which takes the zoom over
    /// from the automatic field of view for good (until a new camera).
    pub(in crate::renderer) fn manual_zoom(&mut self, delta: f32) {
        self.auto_zoom = false;
        self.zoom = (self.zoom + delta).clamp(0.1, 4.0);
    }

    /// The camera follows a subject that stands on the ground
    /// (`Camera::UpdateFollowPedCamera_436540`).
    pub fn follow_subject(&mut self, x: f32, y: f32, z: f32) {
        self.center_x = x;
        self.center_y = y;
        self.lead = (0.0, 0.0);
        self.lead_velocity = (0.0, 0.0);
        let target = self.elevation + (z - 2.0).max(ENGINE_STREET_CAM_Z);
        self.depth = target.min(CAMERA_MAX_Z);
        self.depth_velocity = 0.0;
    }

    /// The camera follows a car (`Camera::UpdateFollowCarCamera_4364A0`).
    ///
    /// A car that drives fast is seen from further away and the camera
    /// moves in front of it (`Camera::ApplyCarVelocityCameraOffset_436200`).
    pub fn follow_car(&mut self, x: f32, y: f32, z: f32, velocity: (f32, f32)) {
        let (lead_x, lead_y, target_depth) = car_velocity_camera_offset(velocity, z, self.zoom);
        self.follow_car_offset(x, y, lead_x, lead_y, target_depth);
    }

    /// The camera follows a train (`Camera::ApplyCarVelocityCameraOffset`
    /// for a train car).
    ///
    /// A train is always seen from the fixed height of eight over its
    /// street height (`speed = kFpHalf * kFpSixteen`), whatever its
    /// speed, and the camera does not move in front of it: there is no
    /// lead in the direction of travel (`!IsTrainModel` guards the
    /// offset).  The height still eases like a car's.
    pub fn follow_train_car(&mut self, x: f32, y: f32, z: f32) {
        let base = (z - 2.0).max(ENGINE_STREET_CAM_Z);
        self.follow_car_offset(x, y, 0.0, 0.0, base + 8.0);
    }

    /// Follow a car with the lead and the height already worked out
    /// (`Camera::ApplyCarVelocityCameraOffset_436200`).
    fn follow_car_offset(&mut self, x: f32, y: f32, lead_x: f32, lead_y: f32, target_depth: f32) {
        // The lead eases towards its target (`SmoothApproach_4F7540`), so
        // the camera does not jump when the car gets faster.
        let max_speed = (self.depth * CAMERA_SPEED_SHARE).max(CAMERA_APPROACH_STEP);
        self.lead.0 = smooth_approach(
            self.lead.0,
            lead_x,
            &mut self.lead_velocity.0,
            CAMERA_APPROACH_STEP,
            max_speed,
        );
        self.lead.1 = smooth_approach(
            self.lead.1,
            lead_y,
            &mut self.lead_velocity.1,
            CAMERA_APPROACH_STEP,
            max_speed,
        );
        self.center_x = x + self.lead.0;
        self.center_y = y + self.lead.1;
        // The height of the camera eases towards the height of the car
        // (`SmoothApproachClamped_4F75D0`).
        let target = (self.elevation + target_depth).min(CAMERA_MAX_Z);
        self.depth = smooth_approach_clamped(
            self.depth,
            target,
            &mut self.depth_velocity,
            CAMERA_DEPTH_STEP,
            CAMERA_DEPTH_MAX_SPEED,
            CAMERA_DEPTH_FALL,
            CAMERA_DEPTH_MAX_FALL,
        );
    }

    /// The camera is higher (`Camera::IncreaseElevation_4357F0`).
    pub fn increase_elevation(&mut self) {
        if self.elevation < CAMERA_MAX_ELEVATION {
            self.elevation += CAMERA_ELEVATION_STEP;
        }
    }

    /// The camera is lower (`Camera::DecreaseElevation_435810`).
    pub fn decrease_elevation(&mut self) {
        if self.elevation > 0.0 {
            self.elevation -= CAMERA_ELEVATION_STEP;
        }
    }
}

/// `Camera::ApplyCarVelocityCameraOffset_436200`.
///
/// The camera of a fast car is higher (`*pOutZ += speed`) and in front of
/// the car, along its velocity.  The result is the lead of the camera in
/// front of the car (in tiles) and the height of the camera.
///
/// The speed of the engine is the speed of the car times sixteen
/// (`kFpSixteen`), and the camera moves away from the car above the speed
/// of 1.5 (`kFpOneAndHalf`).
fn car_velocity_camera_offset(velocity: (f32, f32), car_z: f32, zoom: f32) -> (f32, f32, f32) {
    let base = (car_z - 2.0).max(ENGINE_STREET_CAM_Z);
    let speed = (velocity.0 * velocity.0 + velocity.1 * velocity.1).sqrt() * CAMERA_SPEED_SCALE;
    if speed <= CAMERA_SPEED_LIMIT {
        return (0.0, 0.0, base);
    }
    let depth = base + speed;
    // The angle of the velocity (`Fix16_Point::GetAngle_40ACD0`): 0 is
    // south, the angle grows counter-clockwise.
    let angle = velocity.0.atan2(velocity.1).to_degrees().rem_euclid(360.0);
    // A car that drives diagonally needs more room in front of it.
    let diagonal = (angle > 45.0 && angle < 135.0) || (angle > 225.0 && angle < 315.0);
    let dist = if diagonal {
        CAMERA_OFFSET_DIAGONAL
    } else {
        CAMERA_OFFSET
    };
    // The distance is a number of pixels of the engine's screen; the
    // screen scale of the engine is 640 * zoom.
    let radius = dist * (8.0 - car_z + depth) / (CAMERA_SCREEN_SCALE * zoom);
    let (sin, cos) = angle.to_radians().sin_cos();
    (radius * sin, radius * cos, depth)
}

/// `SmoothApproach_4F7540`: the camera moves towards its target.
///
/// The speed of the camera grows by `step` every tick, up to `max_speed`,
/// and the camera stops on the target when it is closer than its speed.
fn smooth_approach(
    current: f32,
    target: f32,
    velocity: &mut f32,
    step: f32,
    max_speed: f32,
) -> f32 {
    let delta = target - current;
    if delta > 0.0 {
        if *velocity >= 0.0 {
            if *velocity + step <= delta {
                *velocity += step;
                if *velocity > max_speed {
                    *velocity = max_speed;
                }
            } else {
                *velocity = delta;
            }
        } else {
            *velocity = 0.0;
        }
    } else if delta < 0.0 {
        if *velocity <= 0.0 {
            if *velocity - step >= delta {
                *velocity -= step;
                if *velocity < -max_speed {
                    *velocity = -max_speed;
                }
            } else {
                *velocity = delta;
            }
        } else {
            *velocity = 0.0;
        }
    } else {
        *velocity = 0.0;
    }
    current + *velocity
}

/// `SmoothApproachClamped_4F75D0`: the height of the camera moves towards
/// its target.
///
/// The height may rise quickly (up to `max_speed` per tick) but it falls
/// slowly, and never faster than `max_fall`.
fn smooth_approach_clamped(
    current: f32,
    target: f32,
    velocity: &mut f32,
    step: f32,
    max_speed: f32,
    fall: f32,
    max_fall: f32,
) -> f32 {
    let delta = target - current;
    if delta > 0.0 {
        if *velocity >= 0.0 {
            if *velocity + step <= delta {
                *velocity += step;
                if *velocity > max_speed {
                    *velocity = max_speed;
                }
            } else {
                *velocity = delta;
            }
        } else {
            *velocity = 0.0;
        }
    } else if delta >= 0.0 || *velocity > 0.0 {
        *velocity = 0.0;
    } else if *velocity - fall >= delta {
        *velocity -= fall;
        if *velocity < -max_fall {
            *velocity = -max_fall;
        }
    } else {
        *velocity = delta;
    }
    current + *velocity
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The camera of a car that stands still is the street camera.
    #[test]
    fn the_camera_of_a_still_car_is_the_street_camera() {
        let mut camera = MapCamera::new();
        camera.follow_car(10.0, 20.0, 2.0, (0.0, 0.0));
        assert_eq!(camera.center_x, 10.0);
        assert_eq!(camera.center_y, 20.0);
        assert_eq!(camera.depth, ENGINE_STREET_CAM_Z);
    }

    /// A car that drives fast is seen from further away
    /// (`Camera::ApplyCarVelocityCameraOffset_436200`).
    #[test]
    fn a_fast_car_is_seen_from_further_away() {
        let mut camera = MapCamera::new();
        // The car drives east with 0.24 tiles per tick.
        camera.follow_car(10.0, 20.0, 2.0, (0.24, 0.0));
        // The speed of the engine is the speed of the car times sixteen.
        let target = ENGINE_STREET_CAM_Z + 0.24 * CAMERA_SPEED_SCALE;
        assert!(
            camera.depth > ENGINE_STREET_CAM_Z,
            "the camera is higher: {}",
            camera.depth
        );
        assert!(
            camera.depth <= target,
            "the camera does not jump over its target: {} <= {}",
            camera.depth,
            target
        );
        // The camera moves in front of the car, along its velocity.
        assert!(
            camera.center_x > 10.0,
            "the camera is in front of the car: {}",
            camera.center_x
        );
        assert_eq!(camera.center_y, 20.0, "the camera stays on the road");
    }

    /// A car that drives slowly does not move the camera.
    #[test]
    fn a_slow_car_does_not_move_the_camera() {
        let mut camera = MapCamera::new();
        // The limit of the engine is 1.5, so 0.09 tiles per tick is slow.
        camera.follow_car(10.0, 20.0, 2.0, (0.09, 0.0));
        assert_eq!(camera.depth, ENGINE_STREET_CAM_Z);
        assert_eq!(camera.center_x, 10.0);
        assert_eq!(camera.center_y, 20.0);
    }

    /// The camera eases towards its target instead of jumping.
    #[test]
    fn the_camera_eases_towards_its_target() {
        let mut camera = MapCamera::new();
        camera.follow_car(10.0, 20.0, 2.0, (0.24, 0.0));
        let first = camera.depth;
        assert!(first > ENGINE_STREET_CAM_Z);
        camera.follow_car(10.0, 20.0, 2.0, (0.24, 0.0));
        assert!(
            camera.depth > first,
            "the camera comes closer to its target: {} -> {}",
            first,
            camera.depth
        );
    }

    /// The manual height of the camera (`Camera::IncreaseElevation_4357F0`).
    #[test]
    fn the_camera_can_be_lifted_and_lowered() {
        let mut camera = MapCamera::new();
        camera.increase_elevation();
        assert_eq!(camera.elevation, CAMERA_ELEVATION_STEP);
        camera.follow_subject(10.0, 20.0, 2.0);
        assert_eq!(camera.depth, ENGINE_STREET_CAM_Z + CAMERA_ELEVATION_STEP);
        camera.decrease_elevation();
        assert_eq!(camera.elevation, 0.0);
    }

    /// At the classic 640 pixels the automatic field of view is the classic
    /// zoom, and a narrower window keeps it (it never zooms in).
    #[test]
    fn the_classic_width_keeps_the_classic_zoom() {
        assert_eq!(adaptive_zoom(640.0, MAX_FIELD_OF_VIEW), ENGINE_DEFAULT_ZOOM);
        assert_eq!(adaptive_zoom(320.0, MAX_FIELD_OF_VIEW), ENGINE_DEFAULT_ZOOM);
        // A zero or negative width falls back to the classic zoom.
        assert_eq!(adaptive_zoom(0.0, MAX_FIELD_OF_VIEW), ENGINE_DEFAULT_ZOOM);
    }

    /// A window twice as wide shows twice the city at the classic tile
    /// size: the zoom falls back by half.
    #[test]
    fn a_wider_window_reveals_more_city() {
        let twice = adaptive_zoom(1280.0, MAX_FIELD_OF_VIEW);
        assert!(
            (twice - ENGINE_DEFAULT_ZOOM / 2.0).abs() < 1e-6,
            "the zoom halves: {twice}"
        );
        // The visible width is `(cam_height - z) / zoom`, so halving the
        // zoom doubles the visible width.
        let cam = 9.0f32; // cam_height - z
        let classic_tiles = cam / ENGINE_DEFAULT_ZOOM;
        let wide_tiles = cam / twice;
        assert!(
            (wide_tiles - 2.0 * classic_tiles).abs() < 1e-3,
            "twice the city shows: {classic_tiles} -> {wide_tiles}"
        );
    }

    /// A very wide window stops revealing more at the cap.
    #[test]
    fn the_field_of_view_is_capped() {
        let capped = adaptive_zoom(3840.0, MAX_FIELD_OF_VIEW);
        let floor = ENGINE_DEFAULT_ZOOM / MAX_FIELD_OF_VIEW;
        assert!(
            (capped - floor).abs() < 1e-6,
            "the zoom is held at the cap: {capped}"
        );
        // An even wider window does not zoom out further.
        assert_eq!(adaptive_zoom(7680.0, MAX_FIELD_OF_VIEW), capped);
    }

    /// The Display Setup setting is the cap: a lower cap shows less city on
    /// the same wide window, and a cap of 1 is the classic framing everywhere.
    #[test]
    fn the_field_of_view_setting_is_the_cap() {
        // At 1.5x the wide window is held at 1.5, not the default 2.5.
        let capped = adaptive_zoom(3840.0, 1.5);
        assert!(
            (capped - ENGINE_DEFAULT_ZOOM / 1.5).abs() < 1e-6,
            "the lower cap holds: {capped}"
        );
        // A cap of 1 is the classic zoom at every width (auto-FOV off).
        assert_eq!(adaptive_zoom(3840.0, 1.0), ENGINE_DEFAULT_ZOOM);
        assert_eq!(adaptive_zoom(1280.0, 1.0), ENGINE_DEFAULT_ZOOM);
        // The camera applies its own cap.
        let mut camera = MapCamera::new();
        camera.set_max_field_of_view(1.0);
        camera.apply_auto_zoom(1920.0);
        assert_eq!(camera.zoom, ENGINE_DEFAULT_ZOOM, "a 1x cap stays classic");
    }

    /// The automatic field of view follows the window until the player
    /// zooms by hand, which takes it over for good.
    #[test]
    fn a_manual_zoom_takes_over_from_the_auto() {
        let mut camera = MapCamera::new();
        // Automatic: the zoom follows the window width.
        camera.apply_auto_zoom(1280.0);
        assert!(
            (camera.zoom - ENGINE_DEFAULT_ZOOM / 2.0).abs() < 1e-6,
            "the wide window zoomed out: {}",
            camera.zoom
        );
        camera.apply_auto_zoom(640.0);
        assert_eq!(camera.zoom, ENGINE_DEFAULT_ZOOM, "back to classic");
        // The player zooms by hand: the automatic mode is off.
        camera.manual_zoom(-0.05);
        let held = camera.zoom;
        assert!((held - (ENGINE_DEFAULT_ZOOM - 0.05)).abs() < 1e-6);
        // Resizing the window no longer moves the zoom.
        camera.apply_auto_zoom(1920.0);
        assert_eq!(camera.zoom, held, "the manual zoom is kept");
    }
}
