//! The heads-up display: health, armour, score and the weapon icons.

use super::*;
use crate::sty_font::TextStyle;

/// The font of the HUD: **font 1** of the style file of the city.
///
/// The city styles (`wil`, `bil`, `ste`) hold seven fonts; font 1 is the
/// small one (12x25 pixels) that has the lower case letters as well.  The
/// original game draws the text of the city with the fonts of its style
/// file, so the HUD uses them too (the notes §28.3).
pub(super) const HUD_FONT: usize = 1;

/// The height of a line of the HUD font, in the pixels of the unscaled font.
///
/// This is the fallback for when the style file has no such font; the real
/// value is read from the style file (see [`crate::sty_font::StyFont::line_height`]).
pub(super) const HUD_LINE_HEIGHT: f32 = 25.0;

/// The width of a space of the HUD font, in the pixels of the unscaled font.
///
/// This is the fallback for when the style file has no such font; the real
/// value is read from the style file (see [`crate::sty_font::StyFont::space_advance`]).
pub(super) const HUD_SPACE_ADVANCE: f32 = 12.0;

/// The sign the HUD shows under the icon of a weapon with infinite ammo.
///
/// The engine writes "K.F." there (`Hud_PlayerStats::DrawAmmo_5D6060`);
/// the rebuild uses the infinity sign, which says the same thing at a
/// glance.  It is the Unicode character U+221E - the game font does not
/// have it, so the fallback font of the game draws it.
pub(super) const INFINITE_AMMO_TEXT: &str = "∞";

/// The ammo counter under the icon of the weapon in the hands.
///
/// The number of clips, or the infinity sign when the weapon has infinite
/// ammo.
pub(super) fn ammo_text(weapon: &crate::weapons::Weapon) -> String {
    if weapon.is_infinite_ammo() {
        INFINITE_AMMO_TEXT.to_string()
    } else {
        weapon.clips().to_string()
    }
}

/// The width of the column with the clock, the bars and the money.
pub(super) const BAR_WIDTH: f32 = 120.0;
/// The height of a line of the clock of the day, in screen pixels.
pub(super) const CLOCK_HEIGHT: f32 = 33.0;
/// The height of a line of the ammo counter, in screen pixels.
pub(super) const AMMO_HEIGHT: f32 = 25.0;
/// The height of a line of the money, in screen pixels.
pub(super) const MONEY_HEIGHT: f32 = 25.0;
/// The height of a line of the name of the radio station, in screen pixels.
pub(super) const RADIO_NAME_HEIGHT: f32 = 30.0;
/// The seconds the name of the car stays on the screen
/// (`Hud_CarName::mDisplayTime` = 120 logic ticks at 30 Hz, reG2
/// `Source/Hud.cpp:2660`).
pub(super) const CAR_NAME_SECONDS: f32 = 4.0;
/// The height of a line of the car name, in screen pixels: the engine
/// draws it with the car name font (`sCarNameFont`, `Hud.cpp:54`); the
/// rebuild draws it at the height of the radio station name.
pub(super) const CAR_NAME_HEIGHT: f32 = 30.0;
/// The height of a line of the pickup text, in screen pixels: the native
/// line height of the HUD font, drawn unscaled like the engine's
/// `DrawStringScaledPalette` of the pickup text (`Hud_PickupText::Draw`).
pub(super) const PICKUP_TEXT_HEIGHT: f32 = 25.0;
/// The font of the mission message overlay (`gMessageFont_7062F0`,
/// `gStyleMessageFont`): the big font 0 of the style file.
pub(super) const MESSAGE_FONT: usize = 0;
/// How many logic ticks a mission message stays (`Hud_Message::
/// ShowMessage` sets `mTimeToShow = 90`).
pub(super) const MESSAGE_TICKS: u8 = 90;
/// The priorities of `Hud_Message::ShowMessage`
/// (`hud_message_priority.hpp`): a new message replaces the one being
/// shown unless the shown one has a higher priority.  Every message the
/// rebuild shows is a mission message (`important_3`); the normal one is
/// the priority the engine's constructor starts with, and what the death
/// texts and score messages (not modelled yet) would use.
pub(super) const MESSAGE_PRIORITY_NORMAL: i32 = 1;
pub(super) const MESSAGE_PRIORITY_IMPORTANT: i32 = 3;
/// The width the message text wraps at (`LayoutMessage`'s 580 of the
/// 640-wide frame).
pub(super) const MESSAGE_WRAP_WIDTH: f32 = 580.0;
/// How far below the top of the screen the pickup text sits, in screen
/// pixels (the engine draws it at y = 32 of its 640x480 frame).
pub(super) const PICKUP_TEXT_TOP: f32 = 32.0;
/// How many logic ticks the pickup text stays on the screen
/// (`Hud_PickupText::ShowPickupText` sets the timer to 90).
pub(super) const PICKUP_TEXT_TICKS: u8 = 90;
/// How many logic ticks a brief stays on the screen.  The engine times a
/// brief by its length (`mNumChars * mTextSpeed` in
/// `Hud_Brief::StartCurrentBrief`); the rebuild keeps it simple.
pub(super) const BRIEF_TEXT_TICKS: u8 = 150;
/// How many logic ticks pass between two consecutive briefs, so they don't
/// follow each other immediately.
pub(super) const BRIEF_GAP_TICKS: u8 = 30;

/// The brief's plain color (white) and its light-blue highlight color,
/// toggled by each `#` in the text.  The `#W`/`#B`/`#C`/`#G` letter codes
/// are the credits roll's (`game/credits.rs`); in mission briefs the
/// engine's `DrawString` treats `#` only as a palette swap and never
/// consumes the character after it (`Draw.cpp:416`).
pub(super) const BRIEF_COLOR_WHITE: egui::Color32 = egui::Color32::WHITE;
pub(super) const BRIEF_COLOR_HIGHLIGHT: egui::Color32 = egui::Color32::from_rgb(135, 206, 250);

/// One segment of brief text with a single color.
#[derive(Clone)]
struct BriefRun {
    text: String,
    color: egui::Color32,
}

/// Parse brief text into colored runs.  Each `#` toggles the light-blue
/// highlight on or off and is not drawn itself; the character after it is
/// ordinary text (`#colour#` is a highlighted "colour", the engine's
/// reading in `DrawString`).
fn parse_brief_runs(text: &str) -> Vec<BriefRun> {
    let mut runs: Vec<BriefRun> = Vec::new();
    let mut highlight = false;
    let mut current = String::new();

    for ch in text.chars() {
        if ch == '#' {
            // Flush the current run before the toggle takes effect.
            if !current.is_empty() {
                runs.push(BriefRun {
                    text: current.clone(),
                    color: if highlight {
                        BRIEF_COLOR_HIGHLIGHT
                    } else {
                        BRIEF_COLOR_WHITE
                    },
                });
                current.clear();
            }
            highlight = !highlight;
        } else {
            current.push(ch);
        }
    }

    if !current.is_empty() {
        runs.push(BriefRun {
            text: current,
            color: if highlight {
                BRIEF_COLOR_HIGHLIGHT
            } else {
                BRIEF_COLOR_WHITE
            },
        });
    }

    runs
}

/// The face a brief opens with (`GetBriefFaceIdx`, `Hud.cpp:2325`): the
/// brief's first character names the speaker.  The GXT texts carry the
/// codes as Unicode Roman numerals (`0x216B` krishna (6), `0x216C`
/// loonies (1), `0x216D` mafia (7), `0x216E` neutral (8), `0x2170`
/// police (9), `0x2172` rednecks (4), `0x2173` scientists (5), `0x2179`
/// yakuza (2), `0x217A` zaibatsu (3)); anything else is the neutral
/// face 8 the engine falls back to.
fn brief_face_idx(text: &str) -> usize {
    match text.chars().next().map(|c| c as u32) {
        Some(0x216C) => 1,
        Some(0x2179) => 2,
        Some(0x217A) => 3,
        Some(0x2172) => 4,
        Some(0x2173) => 5,
        Some(0x216B) => 6,
        Some(0x216D) => 7,
        Some(0x2170) => 9,
        _ => 8,
    }
}

/// Strip leading mission-type codes and gang speaker codes from each line
/// of the text.  The GTA2 GXT files prefix some brief lines with gang
/// speaker codes (various codes in the 0x216B-0x217A and 0x6800 ranges) or
/// a mission-type code ('D'); neither is part of the displayed text.
fn strip_mission_codes(text: &str) -> String {
    text.lines()
        .map(|line| {
            // Strip gang speaker codes (they map to Unicode Roman numerals
            // or CJK characters which would fall back to egui's default font).
            let stripped = if let Some(c) = line.chars().next() {
                if (0x216B..=0x217A).contains(&(c as u32)) || c as u32 == 0x6800 {
                    // Gang speaker code - skip it
                    line.chars().skip(1).collect::<String>()
                } else {
                    line.to_string()
                }
            } else {
                line.to_string()
            };
            // Strip leading 'D' mission-type code.
            stripped.strip_prefix('D').unwrap_or(&stripped).to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The places of the parts of the HUD.
///
/// The weapon and its ammo are at the top of the column next to the clock;
/// the bars and the money are below them, so that nothing overlaps.
#[derive(Debug, Clone, Copy)]
pub(super) struct HudLayout {
    /// The icon of the weapon in the hands.
    pub icon: egui::Rect,
    /// The top of the ammo counter, under the icon.
    pub ammo_top: f32,
    /// The top of the column with the bars and the money.
    pub column_top: f32,
    /// The top of the column with the clock and the weapon.
    pub top: f32,
    /// The right edge of the column with the bars and the money.
    pub right: f32,
    /// The right edge of the column with the weapon.
    pub weapon_right: f32,
}

/// The places of the parts of the HUD.
///
/// `icon_size` is the size of the icon of the weapon in the hands; it is
/// empty when the player holds no weapon.
pub(super) fn hud_layout(screen: egui::Rect, icon_size: [usize; 2]) -> HudLayout {
    let right = screen.right() - 18.0;
    let top = screen.top() + 12.0;
    // The right edge of the column of the weapon.
    let weapon_right = right - BAR_WIDTH - 14.0;
    // The icons keep their own size, but they never grow over the column.
    let (width, height) = if icon_size[0] > 0 && icon_size[1] > 0 {
        let scale = (BAR_WIDTH / icon_size[0] as f32)
            .min(1.5)
            .min(44.0 / icon_size[1] as f32);
        (icon_size[0] as f32 * scale, icon_size[1] as f32 * scale)
    } else {
        (0.0, 0.0)
    };
    let icon = egui::Rect::from_min_size(
        egui::pos2(weapon_right - width, top),
        egui::vec2(width, height),
    );
    let ammo_top = icon.bottom() + 2.0;
    // The column below the clock and the weapon starts under the taller of
    // the two, so that nothing overlaps.
    let column_top = (top + CLOCK_HEIGHT + 8.0).max(ammo_top + AMMO_HEIGHT + 4.0);
    HudLayout {
        icon,
        ammo_top,
        column_top,
        top,
        right,
        weapon_right,
    }
}

impl MapRenderer {
    /// Queue the name of a collected pickup for the top centre of the
    /// screen (`Hud_PickupText::ShowPickupText`, `Hud.cpp:2712`): the
    /// engine looks the model up as the GXT key `c%02d` of the pickup
    /// index (the model minus 200, through its `u8` parameter).  The
    /// renderer has no GXT table, so it queues the key and the game
    /// hands the resolved string back with [`Self::show_pickup_text`].
    /// One slot, overwritten by a later pickup.
    pub(in crate::renderer) fn queue_pickup_text(&mut self, model: u16) {
        debug_assert!((200..=244).contains(&model), "pickup text of model {model}");
        self.pending_pickup_text = Some(format!("c{:02}", model.wrapping_sub(200)));
    }

    /// The GXT key of the pickup collected this tick, consumed once.
    pub fn take_pickup_text_key(&mut self) -> Option<String> {
        self.pending_pickup_text.take()
    }

    /// The next queued mission message (`DISPLAY_MESSAGE`), if any.  The
    /// game resolves the GXT key and hands the text back with
    /// [`Self::show_message_text`].
    pub fn take_message_text(&mut self) -> Option<String> {
        self.pending_message_text.pop_front()
    }

    /// Queue a brief for the top centre of the screen (`Hud_Brief::
    /// SetHudBriefWithCost_5D3F10`): the GXT key of the text and its cost
    /// parameter (-1 for a brief without a cost).  The game resolves the
    /// key, puts the cost in the `%d` of the text and shows it through
    /// [`Self::show_pickup_text`].  Briefs are queued in a VecDeque so they
    /// don't overwrite each other; the next brief starts after the current
    /// one's show time plus [`BRIEF_GAP_TICKS`] has elapsed.
    pub(in crate::renderer) fn queue_brief_text(&mut self, key: &str, cost: i32) {
        // The car shop answers: shown in the HUD, not kept on the Briefs
        // screen (`None` origin).
        self.pending_brief_text
            .push_back((key.to_string(), cost, None));
    }

    /// Queue a brief of the scripts (a mission brief or a brief of the level
    /// script itself).  The heading is the mission the brief belongs to -
    /// empty for the briefs of the level script, which the game heads with
    /// the area's name.  Script briefs are kept on the Briefs screen under
    /// their heading (`Some` origin).
    pub(in crate::renderer) fn queue_script_brief(&mut self, key: &str, heading: &str) {
        self.pending_brief_text
            .push_back((key.to_string(), -1, Some(heading.to_string())));
    }

    /// The next brief from the queue, if the current one is done and the
    /// gap between briefs has elapsed.  Returns None while a brief is still
    /// showing or during the gap, so briefs are shown one at a time with a
    /// pause between them.  The third element is the Briefs-screen heading
    /// origin: `None` for the car shop answers (not kept), `Some` for the
    /// briefs of the scripts (kept under the heading, empty meaning the
    /// level's own).
    pub fn take_brief_text(&mut self) -> Option<(String, i32, Option<String>)> {
        if self.brief_timer > 0 || self.brief_gap_timer > 0 {
            return None;
        }
        self.pending_brief_text.pop_front()
    }

    /// Show the name of a collected pickup for [`PICKUP_TEXT_TICKS`]
    /// logic ticks (`Hud_PickupText::ShowPickupText`).
    pub fn show_pickup_text(&mut self, text: &str) {
        self.pickup_text = text.to_string();
        self.pickup_text_timer = PICKUP_TEXT_TICKS;
    }

    /// Count the pickup text down one logic tick
    /// (`Hud_PickupText::DecrementTimer`).
    pub(in crate::renderer) fn tick_pickup_text(&mut self) {
        self.pickup_text_timer = self.pickup_text_timer.saturating_sub(1);
    }

    /// Show a brief at the bottom of the screen (`Hud_Brief::
    /// SetHudBriefWithCost` resolved by the game, then
    /// `Hud_Brief::DrawBrief`): the resolved text.  The show time scales
    /// with `text_speed` (1 slow … 5 fast, default 3 = `BRIEF_TEXT_TICKS`);
    /// a gap follows before the next brief can start.  The employer's
    /// animated face (`Hud_Brief::DrawBrief`: the user sprite
    /// `16 + 3 * face + variant` at (32, 443)) is drawn at the left of
    /// the text; its variant talks/blinks over the text's characters.
    pub fn show_brief_text(&mut self, text: &str) {
        self.brief_text = text.to_string();
        self.brief_face_idx = brief_face_idx(text);
        self.brief_face_variant = 0;
        self.brief_face_char = 0;
        self.brief_anim_ticks = 0;
        self.brief_anim_text = strip_mission_codes(text);
        // Show time: BRIEF_TEXT_TICKS * 3 / text_speed, so text_speed 3
        // (the default) shows a brief for BRIEF_TEXT_TICKS ticks.  Slower
        // speeds show it longer, faster speeds shorter.  Clamped so a brief
        // never flashes away instantly or stays forever.
        let ticks = (BRIEF_TEXT_TICKS as u32 * 3 / self.text_speed)
            .clamp(30, BRIEF_TEXT_TICKS as u32 * 2) as u8;
        self.brief_timer = ticks;
        self.brief_gap_timer = BRIEF_GAP_TICKS;
    }

    /// The left edge of the brief in the 640-wide design space
    /// (`Hud_Brief::DrawBrief`'s face x = 32, reG2 `Source/Hud.cpp:2366`).
    ///
    /// The port's minimap sits in the same bottom-left corner: when it
    /// draws, the brief shifts right of its frame (a gap of 8), so the
    /// brief does not draw over the minimap.  The engine's 32 px between
    /// the face and the text is kept.
    pub(in crate::renderer) fn brief_left(&self) -> f32 {
        self.minimap_frame_rect()
            .map_or(32.0, |frame| {
                let screen = self.screen_rect();
                (frame.right() - screen.left()) / screen.width() * 640.0 + 8.0
            })
            .max(32.0)
    }

    /// Show the mission message overlay (`Hud_Message::ShowMessage`,
    /// `Hud.cpp:1652`): the text is upper-cased (`StrToUpper`) and shown
    /// for 90 ticks on the big message font, centred on the screen.  A
    /// new message replaces the one being shown unless the shown one has
    /// a higher priority; every message the rebuild shows is a mission
    /// message (`important_3`), so any message replaces any other.
    pub fn show_message_text(&mut self, text: &str) {
        let priority = MESSAGE_PRIORITY_IMPORTANT;
        if self.message_timer == 0 || priority >= self.message_priority {
            self.message_priority = priority;
            self.message_text = text.to_uppercase();
            self.message_timer = MESSAGE_TICKS;
        }
    }

    /// Count the mission message down one logic tick
    /// (`Hud_Message::DecrementTimeToShow`).
    pub(in crate::renderer) fn tick_message(&mut self) {
        self.message_timer = self.message_timer.saturating_sub(1);
    }

    /// Draw the mission message overlay (`Hud_Message::LayoutMessage` +
    /// `DrawMessage`, `Hud.cpp:1632-1650`).
    ///
    /// The engine draws the message on the big message font (font 0) at its
    /// natural size - a line of it is 64 px of the 640x480 frame, against the
    /// 25 px of the brief's font - wrapped at 580, centred horizontally and a
    /// quarter of the way down (`(480 - block_height) / 4`).  The rebuild
    /// draws the message font at the same natural scale as the brief's, so the
    /// message is the big font the engine shows.
    pub(in crate::renderer) fn draw_message(
        &mut self,
        painter: &egui::Painter,
        screen: egui::Rect,
    ) {
        if self.message_timer == 0 || self.message_text.is_empty() {
            return;
        }
        let scale_x = screen.width() / 640.0;
        let scale_y = screen.height() / 480.0;
        let wrap = MESSAGE_WRAP_WIDTH * scale_x;
        let ctx = painter.ctx().clone();
        let line = self
            .hud_font
            .line_height(MESSAGE_FONT)
            .unwrap_or(HUD_LINE_HEIGHT)
            .max(1.0);
        let space = self
            .hud_font
            .space_advance(MESSAGE_FONT)
            .unwrap_or(HUD_SPACE_ADVANCE);
        let style =
            TextStyle::new(MESSAGE_FONT, 1.0, egui::Color32::WHITE, line).with_space_advance(space);
        let line_h = scale_y * line;

        // Wrap the upper-cased text at the words that fit the width.
        let mut lines: Vec<String> = Vec::new();
        let mut current = String::new();
        for word in self.message_text.split_whitespace() {
            let candidate = if current.is_empty() {
                word.to_string()
            } else {
                format!("{current} {word}")
            };
            if !current.is_empty() && self.hud_font.measure_text(&ctx, &candidate, &style).x > wrap
            {
                lines.push(std::mem::take(&mut current));
                current = word.to_string();
            } else {
                current = candidate;
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }

        // Centred horizontally, a quarter of the screen height down from the
        // top (the engine's `(480 - block_height) / 4`).
        let block_h = lines.len() as f32 * line_h;
        let mut y = screen.top() + (screen.height() - block_h) / 4.0;
        for line_text in &lines {
            self.hud_font.draw_text(
                painter,
                egui::pos2(screen.center().x, y),
                egui::Align2::CENTER_TOP,
                line_text,
                &style,
            );
            y += line_h;
        }
    }

    /// Count the brief down one logic tick, walking the face animation
    /// over the brief's characters every third tick
    /// (`Hud_Brief::UpdateBrief`: a character divisible by 20 blinks the
    /// face (variant 1), any other alternates the talking mouth by its
    /// own parity (variant 0/2)).
    pub(in crate::renderer) fn tick_brief_text(&mut self) {
        if self.brief_timer > 0 {
            self.brief_anim_ticks += 1;
            if self.brief_anim_ticks % 3 == 0 {
                let len = self.brief_anim_text.chars().count();
                if len > 0 {
                    self.brief_face_char = (self.brief_face_char + 1) % len;
                    let c = self
                        .brief_anim_text
                        .chars()
                        .nth(self.brief_face_char)
                        .unwrap_or('\0') as u32;
                    self.brief_face_variant = if c % 20 == 0 { 1 } else { 2 * (c % 2) as u8 };
                }
            }
        }
        self.brief_timer = self.brief_timer.saturating_sub(1);
        self.brief_gap_timer = self.brief_gap_timer.saturating_sub(1);
    }

    /// The style of a piece of HUD text.
    ///
    /// The HUD is drawn with font 1 of the style file of the city.  The text
    /// is scaled so that a line of it is `height` pixels tall; the glyphs of
    /// the font are smaller than their cell, so the line of text is a little
    /// taller than the letters in it.
    pub(super) fn hud_style(&self, height: f32, color: egui::Color32) -> TextStyle {
        // The real metrics of the font are read from the style file; the
        // constants are the fallback for a style file without the font.
        let line = self
            .hud_font
            .line_height(HUD_FONT)
            .unwrap_or(HUD_LINE_HEIGHT)
            .max(1.0);
        let space = self
            .hud_font
            .space_advance(HUD_FONT)
            .unwrap_or(HUD_SPACE_ADVANCE);
        TextStyle::new(HUD_FONT, height / line, color, height).with_space_advance(space)
    }

    /// Draw the heads-up display on the right side of the screen.
    ///
    /// The clock of the day, the armour and the health bars and the money -
    /// the arrangement of GTA San Andreas, with the original game's font.  The
    /// armour is hidden while it is empty.  The weapon in the hands is shown
    /// next to the clock, with the number of clips underneath it, like the
    /// engine's `Hud_PlayerStats::DrawAmmo_5D6060`.
    pub fn draw_hud(&mut self, ui: &mut egui::Ui) {
        let screen = self.screen_rect();
        if screen.width() < 1.0 || screen.height() < 1.0 {
            return;
        }
        let painter = ui.painter_at(screen);

        // The bars of respect of the gangs, on the top left of the screen
        // (`Hud_GangRespectBars::DrawGangRespectBars_5CFA70`).
        self.draw_gang_respect_bars(ui);

        // The guidance arrows (`Hud_Arrow_7C_Array::DrawArrows`): hidden
        // while MINIMAP ONLY shows the minimap alone
        // (`PortMinimap::HidesArrows`).
        if !self.minimap_hides_arrows() {
            self.draw_hud_arrows(ui);
        }

        // The minimap at the bottom left (`PortMinimap::Draw`, with the
        // HUD under the briefs).
        self.draw_minimap(ui);

        // The wanted level as cop heads at the top centre of the screen
        // (`Hud_CopHead_C_Array::DrawWantedLevel`, `Hud.cpp:552`).
        self.draw_cop_heads(&painter, screen);

        // The pagers of the missions on the left of the screen
        // (`Hud_Pager_C_Array::DrawPagers`, `Hud.cpp:2022`).
        self.draw_pagers(ui);

        // The name of the pickup the player just collected, centred at
        // the top of the screen under the cop heads
        // (`Hud_PickupText::Draw`, `Hud.cpp:2703`: `(640 - width) / 2`, 32).
        if self.pickup_text_timer > 0 && !self.pickup_text.is_empty() {
            let style = self.hud_style(PICKUP_TEXT_HEIGHT, egui::Color32::WHITE);
            self.hud_font.draw_text(
                &painter,
                egui::pos2(screen.center().x, screen.top() + PICKUP_TEXT_TOP),
                egui::Align2::CENTER_TOP,
                &self.pickup_text,
                &style,
            );
        }

        // The brief at the bottom of the screen (`Hud_Brief::DrawBrief`,
        // `Hud.cpp:2355`: the text at x = 64, its lines above the bottom
        // edge of the 640x480 frame - `480 - line_spacing * num_lines`).
        //
        // The text is wrapped to fit the screen width, and each `#`
        // toggles the light-blue highlight (`DrawString`'s palette swap).
        // A leading `D` mission-type code is stripped from each line.
        // The mission message overlay (`Hud_Message::DrawMessage`): the
        // big font centred, above the rest of the HUD.
        self.draw_message(&painter, screen);

        // The employer's face at the left of the brief
        // (`Hud_Brief::DrawBrief`: the user sprite `16 + 3 * mFaceIdx +
        // mFaceVariant` at (32, 443) of the 640x480 frame).
        //
        // The minimap of the port sits in this corner too: the face and the
        // text shift right of it, so the brief does not draw over the
        // minimap (the engine has nothing in the corner and keeps the
        // engine's x; the fade alone leaves the two on top of each other).
        // The engine's 32 px between the face and the text is kept.
        let brief_left = self.brief_left();
        if self.brief_timer > 0 {
            let face = 16 + 3 * self.brief_face_idx + self.brief_face_variant as usize;
            let x = screen.left() + brief_left * screen.width() / 640.0;
            let y = screen.top() + 443.0 * screen.height() / 480.0;
            self.draw_user_sprite(&painter, face, x, y);
        }
        if self.brief_timer > 0 && !self.brief_text.is_empty() {
            let clean = strip_mission_codes(&self.brief_text);
            let runs = parse_brief_runs(&clean);
            let scale_x = screen.width() / 640.0;
            let scale_y = screen.height() / 480.0;
            let ctx = painter.ctx().clone();

            // Available width: from the text (32 right of the face) to the
            // right screen edge.
            let text_left = brief_left + 32.0;
            let max_width = screen.width() - text_left * scale_x - 16.0 * scale_x;

            // Build wrapped lines from the coloured runs.  Each token (word
            // or space) is measured with its own colour; when the accumulated
            // width exceeds the available width, the line is broken.
            let mut lines: Vec<Vec<BriefRun>> = Vec::new();
            let mut current_line: Vec<BriefRun> = Vec::new();
            let mut current_width = 0.0;

            for run in &runs {
                // Split the run into words and spaces, preserving spaces.
                let mut tokens: Vec<String> = Vec::new();
                let mut word = String::new();
                for ch in run.text.chars() {
                    if ch.is_ascii_whitespace() {
                        if !word.is_empty() {
                            tokens.push(word.clone());
                            word.clear();
                        }
                        tokens.push(ch.to_string());
                    } else {
                        word.push(ch);
                    }
                }
                if !word.is_empty() {
                    tokens.push(word);
                }

                for token in tokens {
                    let token_run = BriefRun {
                        text: token.clone(),
                        color: run.color,
                    };
                    let token_style = self.hud_style(PICKUP_TEXT_HEIGHT, token_run.color);
                    let token_width = self
                        .hud_font
                        .measure_text(&ctx, &token_run.text, &token_style)
                        .x;

                    if current_width + token_width > max_width && !current_line.is_empty() {
                        lines.push(std::mem::take(&mut current_line));
                        current_width = 0.0;
                    }

                    current_width += token_width;
                    current_line.push(token_run);
                }
            }
            if !current_line.is_empty() {
                lines.push(current_line);
            }

            // Draw each wrapped line below the previous one.
            let num_lines = lines.len().max(1) as f32;
            let mut y = screen.bottom() - scale_y * (37.0 + num_lines * PICKUP_TEXT_HEIGHT);
            for line in &lines {
                let mut x = screen.left() + text_left * scale_x;
                for run in line {
                    let run_style = self.hud_style(PICKUP_TEXT_HEIGHT, run.color);
                    let rect = self.hud_font.draw_text(
                        &painter,
                        egui::pos2(x, y),
                        egui::Align2::LEFT_TOP,
                        &run.text,
                        &run_style,
                    );
                    x += rect.width();
                }
                y += scale_y * PICKUP_TEXT_HEIGHT;
            }
        }

        // The radio station name: at the top left of the screen, under the
        // bars of the gangs, so it does not sit on top of the weapon in the
        // top right corner and does not cover the arrows of the gangs.
        if let Some(ref name) = self.radio_station_name {
            if self.radio_station_timer > 0.0 {
                let style = self.hud_style(
                    RADIO_NAME_HEIGHT,
                    egui::Color32::from_rgb(90, 150, 255), // Same color as armour bar
                );
                let rows = self
                    .gangs
                    .all()
                    .iter()
                    .filter(|gang| gang.kill_respect > 0)
                    .count() as f32;
                self.hud_font.draw_text(
                    &painter,
                    egui::pos2(
                        screen.left() + 18.0,
                        screen.top() + 4.0 + rows * super::gang_hud::GANG_ROW_HEIGHT,
                    ),
                    egui::Align2::LEFT_TOP,
                    name,
                    &style,
                );
            }
        }

        // The name of the car the player got into: at the top centre of
        // the screen (`Hud_CarName::DrawCarName`, reG2 `Source/Hud.cpp:2586`
        // - centred at x = 320 of the 640 px frame), upper case
        // (`Hud::ShowCarName`: `StrToUpper`, `Hud.cpp:2662`), for 120
        // logic ticks (4 s, `mDisplayTime`).  The engine draws the name on
        // a plate of the user sprites 11-13 and slides it in from above
        // (`mYpos` -17 → 22 and back, `Hud::UpdateCarName`); the rebuild
        // draws the text alone and lets it disappear like the radio
        // station name.
        if let Some(ref name) = self.car_name {
            if self.car_name_timer > 0.0 {
                let style = self.hud_style(CAR_NAME_HEIGHT, egui::Color32::WHITE);
                self.hud_font.draw_text(
                    &painter,
                    egui::pos2(screen.center().x, screen.top() + 4.0),
                    egui::Align2::CENTER_TOP,
                    name,
                    &style,
                );
            }
        }

        // The clock of the day: one real second is one in-game minute.
        let minutes = self.clock as u32 % (24 * 60);
        let clock = format!("{:02}:{:02}", minutes / 60, minutes % 60);

        // The weapon in the hands and its ammo, in the column next to the
        // clock.
        //
        // The engine draws the icon of the weapon (`DrawAmmo_5D6060` uses the
        // user sprite `weapon + 85`) with the number of clips underneath it.
        // In a car the selected car weapon is drawn instead of the
        // weapon of the ped (`DrawAmmo_5D6060` on the car weapon).
        let weapon = self.player().and_then(|player| {
            let car_weapon = player.car_index().and_then(|index| {
                self.selected_car_weapon.and_then(|kind| {
                    let slot = kind.index() as usize
                        - crate::weapons::WeaponType::CarBomb.index() as usize;
                    self.parked_cars
                        .get(index)
                        .and_then(|car| car.car_weapons.get(slot))
                        .and_then(|weapon| weapon.as_ref())
                })
            });
            car_weapon
                .or_else(|| player.weapons.current())
                .map(|weapon| (weapon.kind(), ammo_text(weapon)))
        });
        let icon = weapon
            .as_ref()
            .and_then(|(kind, _)| self.weapon_icon(*kind, ui.ctx()));
        let icon_size = icon.as_ref().map_or([0, 0], |texture| texture.resolution());
        let layout = hud_layout(screen, icon_size);
        let right = layout.right;
        let top = layout.top;

        let clock_style = self.hud_style(CLOCK_HEIGHT, egui::Color32::WHITE);
        self.hud_font.draw_text(
            &painter,
            egui::pos2(right, top),
            egui::Align2::RIGHT_TOP,
            &clock,
            &clock_style,
        );

        if let (Some((_, ammo)), Some(texture)) = (weapon, icon) {
            painter.image(
                texture.id(),
                layout.icon,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            // The ammo underneath the icon.
            let ammo_style = self.hud_style(AMMO_HEIGHT, egui::Color32::WHITE);
            self.hud_font.draw_text(
                &painter,
                egui::pos2(layout.weapon_right, layout.ammo_top),
                egui::Align2::RIGHT_TOP,
                &ammo,
                &ammo_style,
            );
        }

        // The bars and the money are below the clock and the weapon.
        let mut y = layout.column_top;

        let Some(player) = self.player() else {
            return;
        };

        // The armour and the health bars.
        const BAR_HEIGHT: f32 = 10.0;
        if player.armour() > 0 {
            Self::draw_bar(
                &painter,
                right,
                y,
                BAR_WIDTH,
                BAR_HEIGHT,
                player.armour() as f32 / 100.0,
                egui::Color32::from_rgb(90, 150, 255),
            );
            y += BAR_HEIGHT + 6.0;
        }
        let health = player.health();
        let health_colour = if health < 30 {
            egui::Color32::from_rgb(220, 60, 50)
        } else {
            egui::Color32::from_rgb(70, 200, 80)
        };
        Self::draw_bar(
            &painter,
            right,
            y,
            BAR_WIDTH,
            BAR_HEIGHT,
            health as f32 / 100.0,
            health_colour,
        );
        y += BAR_HEIGHT + 12.0;

        // The money.
        let money_style = self.hud_style(MONEY_HEIGHT, egui::Color32::from_rgb(120, 230, 120));
        self.hud_font.draw_text(
            &painter,
            egui::pos2(right, y),
            egui::Align2::RIGHT_TOP,
            &format!("${}", player.score()),
            &money_style,
        );
    }

    /// Draw the wanted level as cop heads at the top centre of the screen
    /// (`Hud_CopHead_C_Array::DrawWantedLevel`, `Hud.cpp:552`).
    ///
    /// As many heads as the wanted level is drawn, side by side and centred
    /// (`xpos = (640 - width * level) / 2`).  The heads are the **user
    /// sprites 14 and 15** of the style file - the engine's `user_6` type
    /// (`Hud.cpp:561`, `GetSpriteTrueIndex(user_6, 14)`) - and the frame
    /// flips every two ticks (`Hud_CopHead::UpdateHead`, `Hud.cpp:505`).
    /// While the police pursue the player the heads shake: their height
    /// (`mHeight`) oscillates between -4 and +4 pixels while the frame
    /// flips (`Hud.cpp:520`; `Police::IsBeingPursued_56F800` decides
    /// whether they shake, `Hud.cpp:539`).
    fn draw_cop_heads(&mut self, painter: &egui::Painter, screen: egui::Rect) {
        let level = usize::from(self.wanted_level);
        if level == 0 {
            return;
        }
        let Some(bases) = self.sty_file.sprite_graphic_bases() else {
            return;
        };
        // The frame flips every two logic ticks (`cop_head_anim`).
        let frame = ((self.cop_head_anim / 2) % 2) as usize;
        // The user sprite 14 (frame 0) and 15 (frame 1), decoded once.
        if self.cop_head_icons[frame].is_none() {
            let Some(sprite) = self.sty_file.parse_sprite(
                &self.pal_data,
                bases[4] as usize + 14 + frame,
                crate::sty::SpritePalette::Own,
            ) else {
                return;
            };
            self.cop_head_icons[frame] = Some(WeaponIcon {
                sprite,
                texture: None,
            });
        }
        let Some(icon) = self.cop_head_icons[frame].as_mut() else {
            return;
        };
        if icon.texture.is_none() {
            let width = icon.sprite.width as usize;
            let height = icon.sprite.height as usize;
            if width == 0 || height == 0 {
                return;
            }
            let image =
                egui::ColorImage::from_rgba_unmultiplied([width, height], &icon.sprite.pixels);
            icon.texture = Some(painter.ctx().load_texture(
                "cop_head",
                image,
                egui::TextureOptions::NEAREST,
            ));
        }
        let Some(texture) = icon.texture.as_ref().map(|t| t.id()) else {
            return;
        };
        let width = icon.sprite.width as f32;
        let height = icon.sprite.height as f32;
        if width == 0.0 || height == 0.0 {
            return;
        }
        // Centred at the top of the screen, the heads side by side.  The
        // shake of the pursuit moves them up and down
        // (`y_base + mHeight`, `Hud.cpp:561`).
        let total = width * level as f32;
        let left = screen.center().x - total / 2.0;
        let top = screen.top() + 4.0 + self.cop_head_shake as f32;
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        for i in 0..level {
            let rect = egui::Rect::from_min_size(
                egui::pos2(left + i as f32 * width, top),
                egui::vec2(width, height),
            );
            painter.image(texture, rect, uv, egui::Color32::WHITE);
        }
    }

    /// Draw the pagers of the missions (`Hud_Pager_C_Array::DrawPagers`,
    /// `Hud.cpp:2022`): up to four boxes stacked on the left of the
    /// screen, each a timer and/or a script counter (`DISPLAY_TIMER`,
    /// `ADD_ONSCREEN_COUNTER`).  The frame of a pager is the user
    /// sprites 117 (top), 119 (middle, only with both timer and counter)
    /// and 118 (bottom); the digits are the user sprites 123-132, the
    /// colon 120/121 (blinking with the timer) and the blank 122, and
    /// the flashing light 133 under ten seconds.  The places are the
    /// engine's places of its 640x480 frame, in screen pixels like the
    /// gang respect bars; the stack starts at y = 104 (the bonus stage's
    /// 36 is not modelled - the rebuild has no bonus-stage session flag).
    pub fn draw_pagers(&mut self, ui: &mut egui::Ui) {
        // The user sprites of the pager frame (117 top, 118 bottom, 119
        // middle).
        const FRAME_TOP: usize = 117;
        const FRAME_BOTTOM: usize = 118;
        const FRAME_MIDDLE: usize = 119;
        let screen = self.screen_rect();
        if screen.width() < 1.0 || screen.height() < 1.0 {
            return;
        }
        let Some(displays) = self.script_manager.as_ref().map(|vm| vm.pagers_display()) else {
            return;
        };
        if !displays.iter().any(|d| d.timer >= 0 || d.counter.is_some()) {
            return;
        }
        let painter = ui.painter_at(screen);
        let Some((_, top_w, top_h)) = self.hud_figure_texture(&painter, FRAME_TOP) else {
            return;
        };
        let Some((_, _, bottom_h)) = self.hud_figure_texture(&painter, FRAME_BOTTOM) else {
            return;
        };
        let middle_h = self
            .hud_figure_texture(&painter, FRAME_MIDDLE)
            .map_or(0.0, |(_, _, h)| h);
        // `DrawPagers`: x = width of the top sprite / 2 + 3, the stack
        // steps by the three frame heights.
        let x = screen.left() + (top_w as i32 / 2 + 3) as f32;
        let step = top_h + bottom_h + middle_h;
        let mut y = screen.top() + 104.0;
        for display in &displays {
            self.draw_pager(
                &painter,
                display.timer,
                display.counter,
                x,
                y,
                top_h,
                bottom_h,
                middle_h,
            );
            y += step;
        }
    }

    /// Draw one pager (`Hud_Pager::DrawPager`, `Hud.cpp:1975`): the
    /// frame sprites centred on their places, the counter digits above
    /// the timer digits when both show.
    #[allow(clippy::too_many_arguments)]
    fn draw_pager(
        &mut self,
        painter: &egui::Painter,
        timer: i32,
        counter: Option<i32>,
        x: f32,
        y: f32,
        top_h: f32,
        bottom_h: f32,
        middle_h: f32,
    ) {
        const FRAME_TOP: usize = 117;
        const FRAME_BOTTOM: usize = 118;
        const FRAME_MIDDLE: usize = 119;
        if timer < 0 && counter.is_none() {
            return;
        }
        if timer >= 0 && counter.is_some() {
            self.draw_user_sprite(
                painter,
                FRAME_TOP,
                x,
                y - (top_h as i32 / 2 + middle_h as i32 / 2) as f32,
            );
            self.draw_user_sprite(painter, FRAME_MIDDLE, x, y);
            self.draw_user_sprite(
                painter,
                FRAME_BOTTOM,
                x,
                y + (middle_h as i32 / 2 + bottom_h as i32 / 2) as f32,
            );
            self.draw_pager_counter_digits(painter, x, y - 6.0, counter.unwrap_or_default());
            self.draw_pager_timer_digits(painter, x, y + 6.0, timer);
        } else if timer >= 0 {
            self.draw_user_sprite(painter, FRAME_TOP, x, y - (top_h as i32 / 2) as f32);
            self.draw_user_sprite(painter, FRAME_BOTTOM, x, y + (bottom_h as i32 / 2) as f32);
            self.draw_pager_timer_digits(painter, x, y, timer);
        } else if let Some(counter) = counter {
            self.draw_user_sprite(painter, FRAME_TOP, x, y - (top_h as i32 / 2) as f32);
            self.draw_user_sprite(painter, FRAME_BOTTOM, x, y + (bottom_h as i32 / 2) as f32);
            self.draw_pager_counter_digits(painter, x, y, counter);
        }
    }

    /// The timer digits of a pager (`Hud_Pager::DrawDigits`,
    /// `Hud.cpp:1905`): `MM:SS` of the ticks left (30 per second), the
    /// colon blinking every half second (sprite 121 on the first 8 ticks
    /// of each 15, else 120) and the flashing light (133) under ten
    /// seconds while the colon is on.
    fn draw_pager_timer_digits(&mut self, painter: &egui::Painter, x: f32, y: f32, timer: i32) {
        const COLON_OFF: usize = 120;
        const COLON_ON: usize = 121;
        const DIGIT_BASE: usize = 123;
        const FLASH: usize = 133;
        if timer < 0 {
            return;
        }
        let minutes = (timer / 30) / 60;
        let seconds = (timer / 30) % 60;
        self.draw_user_sprite(
            painter,
            DIGIT_BASE + (minutes / 10) as usize,
            x - 13.0,
            y + 3.0,
        );
        self.draw_user_sprite(
            painter,
            DIGIT_BASE + (minutes % 10) as usize,
            x - 6.0,
            y + 3.0,
        );
        if timer % 15 <= 7 {
            self.draw_user_sprite(painter, COLON_ON, x - 1.0, y + 3.0);
            if timer < 300 {
                self.draw_user_sprite(painter, FLASH, x + 20.0, y + 14.0);
            }
        } else {
            self.draw_user_sprite(painter, COLON_OFF, x - 1.0, y + 3.0);
        }
        self.draw_user_sprite(
            painter,
            DIGIT_BASE + (seconds / 10) as usize,
            x + 4.0,
            y + 3.0,
        );
        self.draw_user_sprite(
            painter,
            DIGIT_BASE + (seconds % 10) as usize,
            x + 11.0,
            y + 3.0,
        );
    }

    /// The counter digits of a pager (`Hud_Pager::DrawCounterDigits`,
    /// `Hud.cpp:1875`): up to four digits right aligned, leading zeroes
    /// blank (the sprite 122).  A negative counter draws as zero (the
    /// engine would index below the digit sprites; the scripts' counters
    /// stay non-negative).
    fn draw_pager_counter_digits(&mut self, painter: &egui::Painter, x: f32, y: f32, counter: i32) {
        const DIGIT_BASE: usize = 123;
        let counter = counter.max(0);
        let ones = counter % 10;
        let mut tens = (counter % 100 - ones) / 10;
        let mut hundreds = (counter % 1000 - tens - ones) / 100;
        let mut thousands = (counter - hundreds * 100 - tens * 10 - ones) / 1000;
        if thousands == 0 {
            thousands = -1;
            if hundreds == 0 {
                hundreds = -1;
                if tens == 0 {
                    tens = -1;
                }
            }
        }
        let blank = DIGIT_BASE - 1;
        let sprite = |digit: i32| {
            if digit < 0 {
                blank
            } else {
                DIGIT_BASE + digit as usize
            }
        };
        self.draw_user_sprite(painter, sprite(ones), x + 11.0, y + 2.0);
        self.draw_user_sprite(painter, sprite(tens), x + 4.0, y + 2.0);
        self.draw_user_sprite(painter, sprite(hundreds), x - 3.0, y + 2.0);
        self.draw_user_sprite(painter, sprite(thousands), x - 10.0, y + 2.0);
    }

    /// Draw a filled bar that is `fraction` full, right aligned at `right`.
    pub(super) fn draw_bar(
        painter: &egui::Painter,
        right: f32,
        top: f32,
        width: f32,
        height: f32,
        fraction: f32,
        colour: egui::Color32,
    ) {
        let rect =
            egui::Rect::from_min_size(egui::pos2(right - width, top), egui::vec2(width, height));
        painter.rect_filled(rect, 1.0, egui::Color32::from_black_alpha(140));
        let filled = rect.shrink(1.0);
        painter.rect_filled(
            egui::Rect::from_min_max(
                filled.left_top(),
                egui::pos2(
                    filled.left() + filled.width() * fraction.clamp(0.0, 1.0),
                    filled.bottom(),
                ),
            ),
            1.0,
            colour,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(runs: &[BriefRun]) -> Vec<(&str, egui::Color32)> {
        runs.iter().map(|r| (r.text.as_str(), r.color)).collect()
    }

    /// A `#` toggles the light-blue highlight; the character after it is
    /// ordinary text (the engine's `DrawString` palette swap), so
    /// `#colour#` is one highlighted word, `c` included.
    #[test]
    fn hash_toggles_the_highlight_without_eating_a_letter() {
        let runs = parse_brief_runs("get the #colour# car");
        assert_eq!(
            texts(&runs),
            vec![
                ("get the ", BRIEF_COLOR_WHITE),
                ("colour", BRIEF_COLOR_HIGHLIGHT),
                (" car", BRIEF_COLOR_WHITE),
            ]
        );
        // Two toggles in a row cancel out, and a trailing `#` draws nothing.
        let runs = parse_brief_runs("##plain#");
        assert_eq!(texts(&runs), vec![("plain", BRIEF_COLOR_WHITE)],);
    }

    /// Plain text is one white run; an unclosed highlight runs to the end.
    #[test]
    fn plain_and_unclosed_brief_text() {
        assert_eq!(
            texts(&parse_brief_runs("steal the car")),
            vec![("steal the car", BRIEF_COLOR_WHITE)]
        );
        assert_eq!(
            texts(&parse_brief_runs("now #drive")),
            vec![
                ("now ", BRIEF_COLOR_WHITE),
                ("drive", BRIEF_COLOR_HIGHLIGHT),
            ]
        );
        assert!(parse_brief_runs("").is_empty());
    }

    /// The mission message shows and counts down: the text is kept
    /// upper-cased (`StrToUpper`) for the 90 ticks it is shown, a new
    /// message replaces the one being shown (`ShowMessage`'s priority
    /// rule - every message the rebuild shows is `important_3`, so any
    /// replaces any), and the queue hands the next one over.
    #[test]
    fn mission_message_shows_and_expires() {
        // The message needs a style file: the plain test renderer has
        // none, so the wil one is swapped in (the same swap the other
        // renderer tests make).
        let mut r = crate::renderer::test_map_renderer();
        if let Ok(data) = std::fs::read(crate::test_data::data_file("wil.sty")) {
            r.sty_file = std::sync::Arc::new(crate::sty::StyFile::parse(&data).unwrap());
            r.pal_data = r.sty_file.extract_palette_data();
            r.hud_font = crate::sty_font::StyFont::from_shared(r.sty_file.clone());
        }
        r.show_message_text("Tutorial!");
        assert_eq!(r.message_text, "TUTORIAL!", "upper-cased");
        assert_eq!(r.message_timer, MESSAGE_TICKS);
        assert_eq!(r.message_priority, MESSAGE_PRIORITY_IMPORTANT);
        // A second message replaces the first while it is showing.
        r.show_message_text("The final job!");
        assert_eq!(r.message_text, "THE FINAL JOB!");
        assert_eq!(r.message_timer, MESSAGE_TICKS, "the timer restarts");
        for _ in 0..MESSAGE_TICKS {
            r.tick_message();
        }
        assert_eq!(r.message_timer, 0);
        // The channel hands the next message over after the last expired.
        r.pending_message_text.push_back("1953".to_string());
        assert_eq!(r.take_message_text(), Some("1953".to_string()));
    }

    /// The brief queue carries the Briefs-screen heading origin: the
    /// briefs of the scripts come with the heading of their mission (empty
    /// for the briefs of the level script itself), the car shop answers
    /// come with none and are not kept.
    #[test]
    fn the_brief_queue_carries_the_heading_origin() {
        let mut r = crate::renderer::test_map_renderer();
        r.queue_script_brief("1901", "wil_lh1");
        r.queue_script_brief("94", "");
        r.queue_brief_text("bdone", 25_000);
        assert_eq!(
            r.take_brief_text(),
            Some(("1901".to_string(), -1, Some("wil_lh1".to_string())))
        );
        assert_eq!(
            r.take_brief_text(),
            Some(("94".to_string(), -1, Some(String::new())))
        );
        assert_eq!(
            r.take_brief_text(),
            Some(("bdone".to_string(), 25_000, None))
        );
        assert_eq!(r.take_brief_text(), None);
    }

    /// The face a brief opens with: the neutral code the tutorial texts
    /// carry (U+216E, "n") is the neutral face 8, the yakuza (U+2179) the
    /// yakuza face 2, and a brief without a code is neutral too.
    #[test]
    fn brief_face_follows_the_first_character() {
        assert_eq!(brief_face_idx("\u{216e}#Downtown#"), 8);
        assert_eq!(brief_face_idx("\u{2179}#Kill the #Zaibatsu#!"), 2);
        assert_eq!(brief_face_idx("\u{217a}#Zaibatsu#!"), 3);
        assert_eq!(brief_face_idx("\u{2170}#Stop!#"), 9);
        assert_eq!(brief_face_idx("no code"), 8);
    }
}
