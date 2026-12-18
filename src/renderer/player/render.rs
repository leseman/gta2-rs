//! The drawing of the player.

use super::anim::grey_pixels;
use super::mesh::draw_flat_sprite;
use super::*;

impl MapRenderer {
    /// Draw the player sprite.
    ///
    /// The sprite is a flat top-down graphic rotated in the XY plane, like
    /// `Sprite::Draw_59EFF0`: the engine's visual shape is the sprite's pixel
    /// size converted with `PixelsToFix16` (1/64 tile per pixel), rotated by
    /// the sprite angle, and projected at `RoundZToLayer(z)`.
    ///
    /// If the player is inside a car, draws the car sprite instead.
    pub(in crate::renderer) fn render_player(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        let camera = self.camera;
        let screen_scale = self.screen_scale(screen.width());

        if let Some(player) = self.player.as_mut() {
            // If the player is in a car, draw the car sprite instead.
            if player.in_car {
                if let Some(car_idx) = player.car_index {
                    if let Some(car) = self.parked_cars.get_mut(car_idx) {
                        // The picture of the car: a damaged car is drawn
                        // with the deltas of the style file over its
                        // picture (`DamageAreaFlags::ApplyDamageDeltas_48F820`).
                        let (x, y, z, rotation) = (car.x, car.y, car.z, car.rotation);
                        let (sprite, texture_slot) = car.picture();
                        let width = sprite.width as usize;
                        let height = sprite.height as usize;
                        if width == 0 || height == 0 {
                            return;
                        }

                        if texture_slot.is_none() {
                            let image = egui::ColorImage::from_rgba_unmultiplied(
                                [width, height],
                                &sprite.pixels,
                            );
                            *texture_slot = Some(ui.ctx().load_texture(
                                "car_sprite",
                                image,
                                egui::TextureOptions::NEAREST,
                            ));
                        }
                        let Some(texture) = texture_slot.as_ref().map(|t| t.id()) else {
                            return;
                        };

                        // `RoundZToLayer_4B9C70`: (z + 1/128) truncated to
                        // 1/64-tile steps.
                        let z = (z * 64.0).round() / 64.0;
                        draw_flat_sprite(
                            ui,
                            screen,
                            &camera,
                            screen_scale,
                            texture,
                            sprite,
                            x,
                            y,
                            z,
                            rotation,
                            1.0,
                        );
                        // The fire of the car is drawn over its picture.
                        crate::renderer::mesh::draw_car_fire(
                            ui,
                            screen,
                            &camera,
                            screen_scale,
                            z,
                            car,
                        );
                        return;
                    }
                }
            }

            let (x, y, z, angle) = (player.x, player.y, player.z, player.angle);
            let on_fire = player.on_fire;
            // The invisible player is drawn grey (the notes §28.9).
            let invisible = player.is_invisible();
            let Some((frame, anim_scale)) = player.current_frame() else {
                return;
            };
            let width = frame.sprite.width as usize;
            let height = frame.sprite.height as usize;
            if width == 0 || height == 0 {
                return;
            }

            if invisible {
                if frame.grey_texture.is_none() {
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [width, height],
                        &grey_pixels(&frame.sprite),
                    );
                    frame.grey_texture = Some(ui.ctx().load_texture(
                        "player_sprite_grey",
                        image,
                        egui::TextureOptions::NEAREST,
                    ));
                }
            } else if frame.texture.is_none() {
                let image =
                    egui::ColorImage::from_rgba_unmultiplied([width, height], &frame.sprite.pixels);
                frame.texture = Some(ui.ctx().load_texture(
                    "player_sprite",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
            }
            let texture = if invisible {
                frame.grey_texture.as_ref().map(|t| t.id())
            } else {
                frame.texture.as_ref().map(|t| t.id())
            };
            let Some(texture) = texture else {
                return;
            };

            // `RoundZToLayer_4B9C70`: (z + 1/128) truncated to 1/64-tile
            // steps.
            let z = (z * 64.0).round() / 64.0;
            // The engine scales the sprite's visual shape during a jump
            // (`Sprite::ApplyScaleToDimensions_59E4C0`), which is what makes
            // the jump readable in the flat top-down view.
            draw_flat_sprite(
                ui,
                screen,
                &camera,
                screen_scale,
                texture,
                &frame.sprite,
                x,
                y,
                z,
                angle,
                anim_scale,
            );
            // The fire of a player that burns is drawn over its picture
            // (`Char::DrawFlamesAndStartScreamTimer_545430`).
            if on_fire {
                self.draw_ped_fire_at(ui, x, y, z + 0.3);
            }
        }
    }
}
