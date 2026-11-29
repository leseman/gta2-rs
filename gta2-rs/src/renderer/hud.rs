//! The heads-up display: health, armour, score and the weapon icons.

use super::*;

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

impl MapRenderer {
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
        let right = screen.right() - 18.0;
        let mut y = screen.top() + 12.0;

        // The width of the column with the clock, the bars and the money.
        const BAR_WIDTH: f32 = 120.0;

        // Radio station name: displayed at top-center for 3 seconds when changed.
        // Draw it at a fixed position above the other HUD elements to avoid layout shifts.
        if let Some(ref name) = self.radio_station_name {
            if self.radio_station_timer > 0.0 {
                let center = screen.center();
                painter.text(
                    egui::pos2(center.x, 4.0), // Fixed position above clock
                    egui::Align2::CENTER_TOP,
                    name,
                    egui::FontId::proportional(26.0),
                    egui::Color32::from_rgb(90, 150, 255), // Same color as armour bar
                );
            }
        }

        // The clock of the day: one real second is one in-game minute.
        let minutes = self.clock as u32 % (24 * 60);
        let clock = format!("{:02}:{:02}", minutes / 60, minutes % 60);
        painter.text(
            egui::pos2(right, y),
            egui::Align2::RIGHT_TOP,
            clock,
            egui::FontId::proportional(28.0),
            egui::Color32::WHITE,
        );
        y += 42.0;

        // The weapon in the hands and its ammo, in the column next to the clock.
        //
        // The engine draws the icon of the weapon (`DrawAmmo_5D6060` uses the
        // user sprite `weapon + 85`) with the number of clips underneath it.
        let weapon = self
            .player()
            .and_then(|player| player.weapons.current())
            .map(|weapon| (weapon.kind(), ammo_text(weapon)));
        if let Some((kind, ammo)) = weapon {
            // The right edge of the weapon column.
            let weapon_right = right - BAR_WIDTH - 14.0;
            if let Some(texture) = self.weapon_icon(kind, ui.ctx()) {
                let [width, height] = texture.size();
                if width > 0 && height > 0 {
                    // The icons keep their own size, but they never grow over
                    // the column.
                    let scale = (BAR_WIDTH / width as f32)
                        .min(1.5)
                        .min(44.0 / height as f32);
                    let width = width as f32 * scale;
                    let height = height as f32 * scale;
                    let rect = egui::Rect::from_min_size(
                        egui::pos2(weapon_right - width, y),
                        egui::vec2(width, height),
                    );
                    painter.image(
                        texture.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                    // The ammo underneath the icon.
                    painter.text(
                        egui::pos2(weapon_right, rect.bottom() + 2.0),
                        egui::Align2::RIGHT_TOP,
                        ammo,
                        egui::FontId::proportional(20.0),
                        egui::Color32::WHITE,
                    );
                }
            }
        }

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
        painter.text(
            egui::pos2(right, y),
            egui::Align2::RIGHT_TOP,
            format!("${}", player.score()),
            egui::FontId::proportional(26.0),
            egui::Color32::from_rgb(120, 230, 120),
        );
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
