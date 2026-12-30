//! The gang respect bars of the HUD, on the top left of the screen.
//!
//! `Hud_GangRespectBars::DrawGangRespectBars_5CFA70` (reG2
//! `Source/Hud.cpp:305`) draws one row for every gang of the level that has
//! a respect change (`GangPool::FirstGang` skips the gangs without
//! `mKillRespectChange`), from the top of the screen downwards:
//!
//! | the part | the user sprite | the place |
//! |---|---|---|
//! | the arrow of the gang | `arrow_colour + 64` | (16, ypos + 2) |
//! | the bar | `arrow_colour + 71` | (64, ypos + 1) |
//! | the empty bar | `arrow_colour + 78` | (64, ypos + 2) |
//! | the positive segments | `arrow_colour + 71` | x = 69, 74, 79, 84 |
//! | the negative segments | `arrow_colour + 71` | x = 59, 54, 49, 44 |
//! | the plus sign | `2 * arrow_colour + 51` | x = 93 |
//! | the minus sign | `2 * arrow_colour + 50` | x = 34 |
//! | the green mission respect | 46 | (64, ypos + 9) |
//! | the yellow mission respect | 47 | (74, ypos + 9) |
//! | the red mission respect | 48 | (84, ypos + 9) |
//!
//! A segment is drawn for every twenty of respect: the four segments of the
//! positive side stand for 20, 40, 60 and 80 (`for (s32 i = 69; i <= 84 &&
//! respect_i >= curr_bar_respect; i += 5)`), and the four of the negative
//! side for -20, -40, -60 and -80.  The plus sign is drawn while the
//! respect is not negative and the minus sign while it is, and both of them
//! blink when the respect is at the end of the bar (100 or -100): the
//! flashing is a random of the engine (`gpRng->get_cur_rng() & 0xF`).
//!
//! The engine draws the figures with `DrawFigureScaled`: `DrawFigure`
//! (`reG2 Source/Draw.cpp:158`) centres every figure on its place - its
//! corners are `x_pos +/- half_w` and `y_pos +/- half_h` - and scales it
//! with the UI scale (`width / 640`).  The figures are not of one size: the
//! arrow of a gang is about 20x20, a segment of the bar 3x10, the empty bar
//! behind them 71x16, the plus and the minus sign 10x10 and the signs of
//! the missions 5x2.  The rebuild draws the same user sprites centred on
//! the same places in the pixels of the screen; the places of the table
//! above are the centres the engine uses.

use super::*;

/// The sprite of the user section that holds the arrow of a gang.
///
/// `Hud_GangRespectBars::DrawGangRespectBars_5CFA70` uses `arrow_colour +
/// 64`, where `arrow_colour` is `pGang->mArrowColour - 1`: the arrow of the
/// first colour of the game is the sprite 64, the one of the second the 65
/// and so on.  The arrows of the game are 40x40 pixels, the segments of the
/// bar 8x8.
const GANG_ARROW_SPRITE: usize = 64;

/// The sprite that holds a segment of the bar of respect.
const GANG_BAR_SPRITE: usize = 71;

/// The sprite that holds the empty bar behind the segments.
const GANG_EMPTY_BAR_SPRITE: usize = 78;

/// The sprite of the plus sign (the respect is not negative).
const GANG_PLUS_SPRITE: usize = 51;

/// The sprite of the minus sign (the respect is negative).
const GANG_MINUS_SPRITE: usize = 50;

/// The green sign of the respect of the mission of a gang.
const GANG_MISSION_GREEN_SPRITE: usize = 46;

/// The yellow sign of the respect of the mission of a gang.
const GANG_MISSION_YELLOW_SPRITE: usize = 47;

/// The red sign of the respect of the mission of a gang.
const GANG_MISSION_RED_SPRITE: usize = 48;

/// The height of a row of the bars of respect, in the pixels of the screen.
///
/// The engine steps `ypos` by 27 after every gang, so the rows are 27
/// pixels apart; the tallest figure of a row - the arrow of the gang, about
/// 20x20 - is centred on its place and fits inside that height.
pub(super) const GANG_ROW_HEIGHT: f32 = 27.0;

/// The left edge of the column of the bars, in the pixels of the screen.
///
/// Every place below is the place of the engine, taken from this edge: the
/// arrow sits at the x 16 of the engine, the bar at 64 and the plus sign
/// at 93.
pub(super) const GANG_LEFT: f32 = 16.0;

/// The x of the first segment of the positive side of the bar, from
/// [`GANG_LEFT`] (`DrawGangRespectBars`: the engine's 69 - 16).
pub(super) const GANG_POSITIVE_FIRST: f32 = 53.0;

/// The x of the first segment of the negative side of the bar, from
/// [`GANG_LEFT`] (the engine's 59 - 16).
pub(super) const GANG_NEGATIVE_FIRST: f32 = 43.0;

/// The distance between two segments of the bar, in the pixels of the
/// screen.
pub(super) const GANG_SEGMENT_STEP: f32 = 5.0;

/// The x of the yellow sign of the respect of the mission of a gang, from
/// [`GANG_LEFT`] (the engine's 74 - 16).
const GANG_MISSION_YELLOW_X: f32 = 58.0;

/// The x of the red sign of the respect of the mission of a gang, from
/// [`GANG_LEFT`] (the engine's 84 - 16).
const GANG_MISSION_RED_X: f32 = 68.0;

/// The respect of the mission of a gang: the green sign.
pub(super) const GANG_MISSION_RESPECT: i8 = -19;

/// The respect of the mission of a gang: the yellow sign.
pub(super) const GANG_MISSION_MORE_RESPECT: i8 = 40;

/// The respect of the mission of a gang: the red sign.
pub(super) const GANG_MISSION_MOST_RESPECT: i8 = 80;

impl MapRenderer {
    /// Draw the bars of respect of the gangs on the top left of the screen.
    ///
    /// `Hud_GangRespectBars::DrawGangRespectBars_5CFA70`: one row for every
    /// gang that has a respect change, the arrow of the gang and the bar of
    /// the respect with its segments, the plus or the minus sign and the
    /// signs of the respect of the missions of the gang.
    pub fn draw_gang_respect_bars(&mut self, ui: &egui::Ui) {
        let screen = self.screen_rect();
        if screen.width() < 1.0 || screen.height() < 1.0 {
            return;
        }
        let painter = ui.painter_at(screen);
        let left = screen.left() + GANG_LEFT;
        // The flashing of the plus and the minus sign at the end of the bar
        // (`gpRng->get_cur_rng() & 0xF > 7u`).
        let flashing = self.ped_rng.next() & 0xF > 7;
        let mut y = screen.top() + 11.0;
        let gangs: Vec<(u8, i8)> = self
            .gangs
            .all()
            .iter()
            .filter(|gang| gang.kill_respect > 0)
            .map(|gang| (gang.arrow_colour, gang.respect))
            .collect();
        for (arrow_colour, respect) in gangs {
            // `GangPool::FirstGang_4BECA0`: a gang without a respect
            // change is not a gang of the pager (they are filtered out).
            let colour = arrow_colour.saturating_sub(1);
            // The arrow of the gang.
            self.draw_user_sprite(&painter, GANG_ARROW_SPRITE + colour as usize, left, y + 2.0);
            // The empty bar behind the segments.
            self.draw_user_sprite(
                &painter,
                GANG_EMPTY_BAR_SPRITE + colour as usize,
                left + 48.0,
                y + 2.0,
            );
            self.draw_user_sprite(
                &painter,
                GANG_BAR_SPRITE + colour as usize,
                left + 48.0,
                y + 1.0,
            );
            // The segments of the respect: one for every twenty, to the
            // right of the bar (`for (s32 i = 69; i <= 84 && respect_i >=
            // curr_bar_respect; i += 5)`).
            let mut segment = GANG_POSITIVE_FIRST;
            for value in [20, 40, 60, 80] {
                if respect >= value {
                    self.draw_user_sprite(
                        &painter,
                        GANG_BAR_SPRITE + colour as usize,
                        left + segment,
                        y + 1.0,
                    );
                }
                segment += GANG_SEGMENT_STEP;
            }
            // The segments of the negative respect: to the left of the bar
            // (`for (s32 j = 59; j >= 44 && respect_i <= curr_bar_respect;
            // j -= 5)`).
            let mut segment = GANG_NEGATIVE_FIRST;
            for value in [-20, -40, -60, -80] {
                if respect <= value {
                    self.draw_user_sprite(
                        &painter,
                        GANG_BAR_SPRITE + colour as usize,
                        left + segment,
                        y + 1.0,
                    );
                }
                segment -= GANG_SEGMENT_STEP;
            }
            // The plus or the minus sign.
            if respect < crate::gangs::HOSTILE_RESPECT {
                if respect > -100 || !flashing {
                    self.draw_user_sprite(
                        &painter,
                        2 * colour as usize + GANG_MINUS_SPRITE,
                        left + 18.0,
                        y + 1.0,
                    );
                }
            } else if respect < 100 || !flashing {
                self.draw_user_sprite(
                    &painter,
                    2 * colour as usize + GANG_PLUS_SPRITE,
                    left + 77.0,
                    y + 1.0,
                );
            }
            // The signs of the respect of the missions of the gang.
            if respect >= GANG_MISSION_RESPECT {
                self.draw_user_sprite(&painter, GANG_MISSION_GREEN_SPRITE, left + 48.0, y + 9.0);
            }
            if respect >= GANG_MISSION_MORE_RESPECT {
                self.draw_user_sprite(
                    &painter,
                    GANG_MISSION_YELLOW_SPRITE,
                    left + GANG_MISSION_YELLOW_X,
                    y + 9.0,
                );
            }
            if respect >= GANG_MISSION_MOST_RESPECT {
                self.draw_user_sprite(
                    &painter,
                    GANG_MISSION_RED_SPRITE,
                    left + GANG_MISSION_RED_X,
                    y + 9.0,
                );
            }
            y += GANG_ROW_HEIGHT;
        }
    }

    /// The texture and pixel size of one figure of the HUD (a user
    /// sprite), decoded and uploaded once and cached in
    /// [`Self::hud_figures`].  `None` when the figure is not in the style
    /// file: the HUD of the city is drawn without it.
    pub(super) fn hud_figure_texture(
        &mut self,
        painter: &egui::Painter,
        index: usize,
    ) -> Option<(egui::TextureId, f32, f32)> {
        while index >= self.hud_figures.len() {
            self.hud_figures.push(None);
        }
        if self.hud_figures[index].is_none() {
            let bases = self.sty_file.sprite_graphic_bases()?;
            let sprite = self.sty_file.parse_sprite(
                &self.pal_data,
                bases[4] as usize + index,
                crate::sty::SpritePalette::Own,
            )?;
            self.hud_figures[index] = Some(WeaponIcon {
                sprite,
                texture: None,
            });
        }
        let figure = self.hud_figures[index].as_mut()?;
        if figure.texture.is_none() {
            let width = figure.sprite.width as usize;
            let height = figure.sprite.height as usize;
            if width == 0 || height == 0 {
                return None;
            }
            let image =
                egui::ColorImage::from_rgba_unmultiplied([width, height], &figure.sprite.pixels);
            figure.texture = Some(painter.ctx().load_texture(
                "hud_figure",
                image,
                egui::TextureOptions::NEAREST,
            ));
        }
        let texture = figure.texture.as_ref().map(|t| t.id())?;
        Some((
            texture,
            figure.sprite.width as f32,
            figure.sprite.height as f32,
        ))
    }

    /// Draw one of the figures of the HUD (a user sprite) at (x, y).
    ///
    /// The figures are the user sprites of the style file of the city
    /// (`sprite_types_enum::user_6`), the same the weapon icons of the HUD
    /// come from.  A figure that is not in the style file is skipped: the
    /// HUD of the city is drawn without it.
    pub(super) fn draw_user_sprite(
        &mut self,
        painter: &egui::Painter,
        index: usize,
        x: f32,
        y: f32,
    ) {
        let Some((texture, width, height)) = self.hud_figure_texture(painter, index) else {
            return;
        };
        painter.image(
            texture,
            gang_figure_rect(x, y, width as u16, height as u16),
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }

    /// Draw one figure of the HUD rotated about its centre by
    /// `rotation_deg` degrees clockwise on the screen (the guidance
    /// arrows of `Hud_Arrow::DrawArrow`, whose sprite points up at
    /// rotation 0): the corners of the sprite's rectangle turn with the
    /// angle, the texture rides on them.
    pub(super) fn draw_user_sprite_rotated(
        &mut self,
        painter: &egui::Painter,
        index: usize,
        center: egui::Pos2,
        rotation_deg: f32,
    ) {
        let Some((texture, width, height)) = self.hud_figure_texture(painter, index) else {
            return;
        };
        let (sin, cos) = rotation_deg.to_radians().sin_cos();
        let corners = [
            (-width / 2.0, -height / 2.0),
            (width / 2.0, -height / 2.0),
            (width / 2.0, height / 2.0),
            (-width / 2.0, height / 2.0),
        ];
        let uvs = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        let mut mesh = egui::Mesh::with_texture(texture);
        for (i, &(cx, cy)) in corners.iter().enumerate() {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: egui::pos2(
                    center.x + cx * cos - cy * sin,
                    center.y + cx * sin + cy * cos,
                ),
                uv: egui::pos2(uvs[i].0, uvs[i].1),
                color: egui::Color32::WHITE,
            });
        }
        let tri = super::mesh::quad_triangle_indices(0);
        mesh.add_triangle(tri[0], tri[1], tri[2]);
        mesh.add_triangle(tri[3], tri[4], tri[5]);
        painter.add(egui::Shape::mesh(mesh));
    }
}

/// The screen rectangle of a HUD figure of `width` x `height` pixels,
/// **centred** on (x, y).
///
/// `DrawFigure` (`reG2 Source/Draw.cpp:158`) draws a figure centred on its
/// place: its corners are `x_pos +/- half_w` and `y_pos +/- half_h`.  The
/// places of the pager are the engine's places, so the figure is centred on
/// them too.  Drawing it with its top left at (x, y) instead shifted every
/// sprite by half of its size - the 71x16 empty bar by 35 pixels to the
/// right - which threw the bar, the plus sign and the rows off the meter
/// (issue #10).
pub(super) fn gang_figure_rect(x: f32, y: f32, width: u16, height: u16) -> egui::Rect {
    let size = egui::vec2(width as f32, height as f32);
    let top_left = egui::pos2(x - size.x / 2.0, y - size.y / 2.0);
    egui::Rect::from_min_size(top_left, size)
}
