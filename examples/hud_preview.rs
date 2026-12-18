//! A preview of the throwing and the shooting.
//!
//! Loads a level, gives the player a weapon and shows the map with the HUD
//! of the renderer - useful to see the shooting and the throwing.
//!
//! Run with: `cargo run --release --example hud_preview`

use eframe::egui;
use gta2_rs::map::{parse_gmp, parse_scr_lighting, parse_scr_player_start, GmpMap};
use gta2_rs::renderer::{MapRenderer, PlayerInput, PlayerSprites};
use gta2_rs::scr::ScrFile;
use gta2_rs::sty::{SpritePalette, StyFile};
use gta2_rs::weapons::WeaponType;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "HUD preview",
        options,
        Box::new(|_cc| Ok(Box::new(App::new()))),
    )
}

struct App {
    renderer: MapRenderer,
    map: GmpMap,
    ticks: u32,
}

impl App {
    fn new() -> Self {
        let sty_data = std::fs::read("GTA2/data/wil.sty").expect("wil.sty");
        let gmp_data = std::fs::read("GTA2/data/wil.gmp").expect("wil.gmp");
        let scr_data = std::fs::read("GTA2/data/wil.scr").expect("wil.scr");
        let sty = StyFile::parse(&sty_data).expect("wil.sty parses");
        let pal_data = sty.extract_palette_data();
        let map = parse_gmp(&gmp_data).expect("wil.gmp parses");
        let lighting = parse_scr_lighting(&scr_data).expect("the lighting");
        let start = parse_scr_player_start(&scr_data).expect("the spawn");
        let mut renderer = MapRenderer::new(sty, pal_data.clone()).expect("the renderer");
        renderer.set_lighting(&map.lights, lighting.ambient, lighting.shading_level, true);
        // The objects the level script places.
        let script_objects = ScrFile::parse(&scr_data).expect("wil.scr parses").objects();
        renderer.set_script_objects(&script_objects, &map);

        // The player's sprites: the ped's own animations.
        let ped_base = renderer.sty_file.sprite_graphic_bases().expect("SPRB")[1] as usize;
        let remap = start.remap;
        let frames = |first: usize, count: usize| {
            (0..count)
                .map(|frame| {
                    renderer.sty_file.parse_sprite(
                        &pal_data,
                        ped_base + first + frame,
                        SpritePalette::PedRemap(remap),
                    )
                })
                .collect::<Option<Vec<_>>>()
                .unwrap_or_default()
        };
        let sprites = PlayerSprites {
            standing: frames(211, 4),
            walk: frames(158, 6),
            run: frames(166, 6),
            walk_weapon: frames(195, 6),
            run_weapon: frames(203, 6),
            fire: frames(297, 1),
            punch: frames(273, 8),
            punch_move: frames(281, 8),
            jump: frames(174, 8),
            fall: frames(239, 17),
            car_door: frames(158, 37),
            knockdown_front: frames(223, 8),
            knockdown_behind: frames(231, 8),
            corpses: [238, 314, 315, 313, 230]
                .iter()
                .map(|index| frames(*index, 1).into_iter().next())
                .collect(),
            electrocuted: frames(309, 5),
        };
        let [x, y, z] = start.position(&map);
        renderer.set_player(x, y, z, start.rotation, sprites, Some(&map));
        {
            let player = renderer.player_mut().expect("the player");
            player.add_armour(60);
            player.add_score(1250);
            player.weapons.add_weapon_with_ammo(WeaponType::Molotov, 10);
        }
        Self {
            renderer,
            map,
            ticks: 0,
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            self.renderer.render(ui, &self.map);
            self.renderer.draw_hud(ui);
        });
        ui.ctx().request_repaint();
        // Charge the throw for a second, then let it go - twice, to see
        // that the weapon can throw again after the reload.
        self.ticks += 1;
        let attack = self.ticks < 30 || (self.ticks >= 90 && self.ticks < 120);
        self.renderer.update_player(
            PlayerInput {
                attack,
                ..Default::default()
            },
            &self.map,
            1.0 / 30.0,
        );
        if self.ticks < 60 || self.ticks % 30 == 0 {
            let p = self.renderer.player().unwrap();
            eprintln!(
                "tick {}: charge {} weapon {:?} clips {:?} bullets {} thrown {} explosions {}",
                self.ticks,
                p.throw_charge,
                p.weapons.current_kind(),
                p.weapons.current().map(|w| w.clips()),
                self.renderer.bullet_count(),
                self.renderer.thrown_count(),
                self.renderer.explosion_count(),
            );
            for (i, o) in self.renderer.thrown_debug().iter().enumerate() {
                eprintln!(
                    "  thrown {}: pos ({:.2}, {:.2}, {:.2}) grenade {} fuse {}",
                    i, o.0, o.1, o.2, o.3, o.4
                );
            }
        }
    }
}
