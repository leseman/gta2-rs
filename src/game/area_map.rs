//! The map of the area.
//!
//! The original game has no map screen, so the map of the area is an
//! addition of the rebuild: a flat, top down picture of the area that is
//! built from the data of the GMP map file.
//!
//! The map is a grid of 256 x 256 cells; every cell of the GMP map is one
//! world unit wide, so the picture of the map has one pixel per cell.  The
//! picture is built once when the area is loaded and is then drawn in the
//! pause menu.

use super::*;
use crate::sty::{StyTile, TileGroups};

/// The width and the height of the map in cells.
pub(super) const MAP_CELLS: usize = 256;

/// How the map is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum MapStyle {
    /// Every surface gets a colour of its own: the roads, the pavements,
    /// the buildings and the water.  The map is easy to read this way.
    Surfaces,
    /// Every cell gets the average colour of the tile graphic of its
    /// ground, so the map shows the city as it is.
    Tiles,
}

/// The picture of the map of the area.
pub(super) struct AreaMap {
    /// The picture of the map: one pixel per cell.
    image: egui::ColorImage,
    /// The texture of the picture.
    ///
    /// It is uploaded to the egui context when the map is drawn for the
    /// first time and is kept until the area is left.
    texture: Option<egui::TextureHandle>,
}

/// The colour of a road.
const COLOUR_ROAD: [u8; 4] = [58, 58, 66, 255];

/// The colour of a pavement.
const COLOUR_PAVEMENT: [u8; 4] = [140, 140, 148, 255];

/// The colour of a building or of any other ground without traffic.
const COLOUR_FIELD: [u8; 4] = [86, 82, 70, 255];

/// The colour of the water.
const COLOUR_WATER: [u8; 4] = [24, 52, 120, 255];

/// The colour of a cell without any ground.
const COLOUR_VOID: [u8; 4] = [0, 0, 0, 255];

impl AreaMap {
    /// Build the picture of the map of the area.
    ///
    /// The ground of a cell is the lowest block of its column: the blocks
    /// above it are the floors of the buildings and the bridges.
    pub(super) fn build(
        map: &GmpMap,
        tiles: &[StyTile],
        groups: &TileGroups,
        style: MapStyle,
    ) -> Self {
        // The colour of every tile graphic is only needed once, so they are
        // calculated before the cells are looked at.  The map of the surfaces
        // does not use them at all.
        let colours = match style {
            MapStyle::Surfaces => Vec::new(),
            MapStyle::Tiles => tile_colours(tiles),
        };
        let mut pixels = vec![0u8; MAP_CELLS * MAP_CELLS * 4];
        for y in 0..MAP_CELLS {
            for x in 0..MAP_CELLS {
                let colour = cell_colour(map, groups, style, &colours, x as i32, y as i32);
                let at = (y * MAP_CELLS + x) * 4;
                pixels[at..at + 4].copy_from_slice(&colour);
            }
        }
        Self {
            image: egui::ColorImage::from_rgba_unmultiplied([MAP_CELLS, MAP_CELLS], &pixels),
            texture: None,
        }
    }

    /// The texture of the map.
    ///
    /// The texture is uploaded to the context of the game when it is needed
    /// and is kept until the area is left.  The cells of the map are drawn
    /// with the nearest neighbour filter, so they stay sharp when the map is
    /// scaled up.
    pub(super) fn texture(&mut self, ctx: &egui::Context) -> egui::TextureHandle {
        if self.texture.is_none() {
            self.texture = Some(ctx.load_texture(
                "area_map",
                self.image.clone(),
                egui::TextureOptions::NEAREST,
            ));
        }
        self.texture.clone().expect("the texture was just uploaded")
    }

    /// The picture of the map.
    #[cfg(test)]
    pub(super) fn image(&self) -> &egui::ColorImage {
        &self.image
    }
}

/// The colour of one cell of the map.
fn cell_colour(
    map: &GmpMap,
    groups: &TileGroups,
    style: MapStyle,
    colours: &[[u8; 4]],
    x: i32,
    y: i32,
) -> [u8; 4] {
    let Some(block) = ground_block(map, x, y) else {
        return COLOUR_VOID;
    };
    let tile = face_tile(block.lid);
    if groups.is_water(tile) {
        return COLOUR_WATER;
    }
    match style {
        MapStyle::Tiles => colours.get(tile as usize).copied().unwrap_or(COLOUR_VOID),
        MapStyle::Surfaces => match block.block_type() {
            BlockType::Road => COLOUR_ROAD,
            BlockType::Pavement => COLOUR_PAVEMENT,
            BlockType::Field => COLOUR_FIELD,
            BlockType::Air => COLOUR_VOID,
        },
    }
}

/// The block at the bottom of the column at (x, y).
fn ground_block(map: &GmpMap, x: i32, y: i32) -> Option<&BlockInfo> {
    if !(0..256).contains(&x) || !(0..256).contains(&y) {
        return None;
    }
    let column = map.columns.get(y as usize * 256 + x as usize)?.as_ref()?;
    for &block_id in column.block_ids.iter() {
        if block_id == 0 {
            continue;
        }
        return map.blocks.get(block_id as usize);
    }
    None
}

/// The average colour of every tile graphic.
///
/// The tile graphics of a style are shared by many cells of the map, so
/// their colour is only calculated once.
fn tile_colours(tiles: &[StyTile]) -> Vec<[u8; 4]> {
    tiles.iter().map(tile_colour).collect()
}

/// The average colour of a tile graphic.
fn tile_colour(tile: &StyTile) -> [u8; 4] {
    let mut sum = [0u32; 3];
    let mut count = 0u32;
    for pixel in tile.pixels.chunks_exact(4) {
        if pixel[3] == 0 {
            continue;
        }
        for channel in 0..3 {
            sum[channel] += pixel[channel] as u32;
        }
        count += 1;
    }
    if count == 0 {
        return COLOUR_VOID;
    }
    [
        (sum[0] / count) as u8,
        (sum[1] / count) as u8,
        (sum[2] / count) as u8,
        255,
    ]
}

/// The name of the neighbourhood the point is in.
///
/// The zones of the map file are named after the keys of the translation
/// file, which hold the name of the neighbourhood: `m37` is `Fruitbat` in
/// Downtown.  The information zones (type 10) hold the names of the places
/// of the city - a police station, a gang area - which the translation file
/// does not know, so only the navigation zones give a neighbourhood.
pub(super) fn neighbourhood<'a>(map: &GmpMap, gxt: &'a Gxt, x: f32, y: f32) -> Option<&'a str> {
    let (x, y) = (x.floor() as i32, y.floor() as i32);
    for zone_type in [1u8, 15] {
        let Some(zone) = map.zone_of_type_at(x, y, zone_type) else {
            continue;
        };
        if let Some(name) = gxt.get(&zone.name) {
            return Some(name);
        }
    }
    None
}

/// The colours of the map and their names, for the legend of the screen.
const LEGEND: [(egui::Color32, &str); 4] = [
    (egui::Color32::from_rgb(58, 58, 66), "ROAD"),
    (egui::Color32::from_rgb(140, 140, 148), "PAVEMENT"),
    (egui::Color32::from_rgb(86, 82, 70), "BUILDING"),
    (egui::Color32::from_rgb(24, 52, 120), "WATER"),
];

/// The place of the map on the screen of the map, in the pixels of the front
/// end (the design space is 640x480 pixels).
const MAP_SCREEN_X: f32 = 0.0;
const MAP_SCREEN_Y: f32 = 0.0;
const MAP_SCREEN_SIZE: f32 = 480.0;

/// The place of the texts next to the map, in the pixels of the front end.
const TEXT_SCREEN_X: f32 = 490.0;
const TEXT_SCREEN_Y: f32 = 16.0;
const TEXT_SCREEN_WIDTH: f32 = 146.0;
const TEXT_SCREEN_HEIGHT: f32 = 448.0;

/// The colour of the marker of the player.
const COLOUR_PLAYER: egui::Color32 = egui::Color32::from_rgb(255, 32, 32);

/// Draw the map of the area into a rectangle.
///
/// The map is a square, so it is fitted into the rectangle without changing
/// its shape and centred in it.
pub(super) fn paint_area_map(ui: &egui::Ui, texture: &egui::TextureHandle, rect: egui::Rect) {
    let side = rect.width().min(rect.height());
    let map_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(side, side));
    egui::Image::new((texture.id(), map_rect.size())).paint_at(ui, map_rect);
}

impl GameApp {
    /// The screen of the map of the area.
    ///
    /// The original game has no map screen; this is an addition of the
    /// rebuild.  The screen shows the flat map of the area with the player
    /// marked, the name of the area and the name of the neighbourhood the
    /// player is in.
    pub(super) fn show_area_map(&mut self, ui: &mut egui::Ui) {
        // The key T swaps the map between the colours of the surfaces and
        // the colours of the city.
        if ui.input(|i| i.key_pressed(egui::Key::T)) {
            self.swap_map_style();
        }

        let available = ui.available_rect_before_wrap();
        let rect = frontend_rect(available);
        // The screen has no picture behind it, so the background is black.
        ui.painter_at(available)
            .rect_filled(available, 0.0, egui::Color32::BLACK);

        // The map is a square on the left of the screen, the texts are on
        // its right.
        let map_rect = design_rect(
            rect,
            MAP_SCREEN_X,
            MAP_SCREEN_Y,
            MAP_SCREEN_SIZE,
            MAP_SCREEN_SIZE,
        );
        match self.area_map.as_mut() {
            Some(area_map) => {
                let texture = area_map.texture(ui.ctx());
                egui::Image::new((texture.id(), map_rect.size())).paint_at(ui, map_rect);
            }
            None => {
                // The area is not loaded, so there is no map to show.
                ui.painter_at(map_rect)
                    .rect_filled(map_rect, 0.0, egui::Color32::from_gray(16));
            }
        }
        self.paint_player_marker(ui, map_rect);

        // The name of the area and the neighbourhood the player is in.
        let area_name = self.map_title();
        let hood = self.neighbourhood_name();

        let mut labels = vec![area_name.clone()];
        if let Some(hood) = &hood {
            labels.push(hood.clone());
        }
        if self.map_style == MapStyle::Surfaces {
            labels.extend(LEGEND.iter().map(|(_, text)| text.to_string()));
        }
        labels.push("BACK".to_string());

        // The texts are drawn with the bitmap font of the game, the way the
        // other screens of the front end do it.
        let column_rect = design_rect(
            rect,
            TEXT_SCREEN_X,
            TEXT_SCREEN_Y,
            TEXT_SCREEN_WIDTH,
            TEXT_SCREEN_HEIGHT,
        );
        let mut column = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(column_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let scale = self.menu_font_scale(&column, &labels, labels.len(), 0.0);

        column.add_space(MENU_TOP_SPACE);
        self.draw_menu_label(&mut column, &area_name, false, true, scale);
        column.add_space(MENU_ENTRY_SPACING);
        if let Some(hood) = &hood {
            self.draw_menu_label(&mut column, hood, false, true, scale);
            column.add_space(MENU_ENTRY_SPACING);
        }

        // The legend of the colours of the map.  The map of the tiles has
        // the colours of the city, so there is nothing to explain.
        if self.map_style == MapStyle::Surfaces {
            for (colour, text) in LEGEND {
                column.horizontal(|ui| {
                    let (swatch, _) =
                        ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                    ui.painter().rect_filled(swatch, 0.0, colour);
                    self.draw_menu_label(ui, text, false, true, scale);
                });
                column.add_space(MENU_ENTRY_SPACING);
            }
        }

        // The hint for the key that swaps the map for the other one.
        column.add_space(MENU_ENTRY_SPACING);
        column.label(egui::RichText::new("T: other map").weak().small());

        // Back at the bottom, like the other menus.
        let mut back = false;
        column.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            let response = self.draw_menu_label(ui, "BACK", false, true, scale);
            if response.clicked() {
                back = true;
            }
            ui.add_space(8.0);
        });
        if back || ui.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter))
        {
            self.play_sfx("sfx_menu_back.wav");
            self.menu_back();
        }
    }

    /// The name of the neighbourhood the player is in.
    fn neighbourhood_name(&self) -> Option<String> {
        let map = self.gmp_map.as_ref()?;
        let position = self.map_renderer.as_ref()?.player_position()?;
        neighbourhood(map, &self.gxt, position[0], position[1]).map(str::to_string)
    }

    /// Draw the map of the area in the other way.
    ///
    /// The map of the surfaces shows the roads, the pavements and the
    /// buildings of the city; the map of the tiles shows the city as it is.
    fn swap_map_style(&mut self) {
        let style = match self.map_style {
            MapStyle::Surfaces => MapStyle::Tiles,
            MapStyle::Tiles => MapStyle::Surfaces,
        };
        let Some(map) = self.gmp_map.as_ref() else {
            return;
        };
        let Some(renderer) = self.map_renderer.as_ref() else {
            return;
        };
        self.area_map = Some(AreaMap::build(
            map,
            &renderer.tiles,
            &renderer.sty_file.tile_groups,
            style,
        ));
        self.map_style = style;
    }

    /// The title of the map: the name of the area.
    ///
    /// The three areas of the original game are the districts of the city -
    /// Downtown, Residential and Industrial.  The bonus stages have a letter
    /// instead of a name.
    fn map_title(&self) -> String {
        if let Some(name) = self.current_map.area_name() {
            return name.to_string();
        }
        match self.current_play {
            PlayMode::Bonus(stage) => {
                let letter = BONUS_LETTERS[stage.min(BONUS_LETTERS.len() - 1)];
                format!("BONUS {letter}")
            }
            _ => "AREA".to_string(),
        }
    }

    /// Draw the marker of the player on the map.
    ///
    /// The position of the player is the position in the world, which is the
    /// position in the map file as well, so the cell of the player is the
    /// cell of the map.
    fn paint_player_marker(&self, ui: &egui::Ui, map_rect: egui::Rect) {
        let Some(position) = self.map_renderer.as_ref().and_then(|r| r.player_position()) else {
            return;
        };
        let (x, y) = (position[0], position[1]);
        if !(0.0..MAP_CELLS as f32).contains(&x) || !(0.0..MAP_CELLS as f32).contains(&y) {
            return;
        }
        let scale = map_rect.width() / MAP_CELLS as f32;
        let centre = egui::pos2(
            map_rect.left() + (x + 0.5) * scale,
            map_rect.top() + (y + 0.5) * scale,
        );
        let radius = (3.0 * scale).max(3.0);
        let painter = ui.painter_at(map_rect);
        painter.circle_stroke(
            centre,
            radius + 1.0,
            egui::Stroke::new(1.5, egui::Color32::WHITE),
        );
        painter.circle_filled(centre, radius, COLOUR_PLAYER);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::preview::write_png;
    use std::path::PathBuf;

    /// The maps of the original game.
    const AREAS: [&str; 3] = ["wil", "bil", "ste"];

    /// The map of an area has the size of the grid of cells.
    #[test]
    fn the_map_has_a_pixel_for_every_cell() {
        let map = GmpMap {
            base: vec![[0; 256]; 256],
            columns: Vec::new(),
            blocks: Vec::new(),
            lights: Vec::new(),
            tile_animations: Vec::new(),
            map_objects: Vec::new(),
            zones: Vec::new(),
            zone_info_indices: Vec::new(),
            zone_infos: Vec::new(),
        };
        let area_map = AreaMap::build(&map, &[], &TileGroups::default(), MapStyle::Surfaces);
        let image = area_map.image();
        assert_eq!(image.width(), MAP_CELLS);
        assert_eq!(image.height(), MAP_CELLS);
    }

    /// A cell without any ground is black.
    #[test]
    fn a_cell_without_ground_is_black() {
        let map = GmpMap {
            base: vec![[0; 256]; 256],
            columns: Vec::new(),
            blocks: Vec::new(),
            lights: Vec::new(),
            tile_animations: Vec::new(),
            map_objects: Vec::new(),
            zones: Vec::new(),
            zone_info_indices: Vec::new(),
            zone_infos: Vec::new(),
        };
        let area_map = AreaMap::build(&map, &[], &TileGroups::default(), MapStyle::Surfaces);
        let pixel = area_map.image().pixels[0];
        assert_eq!(pixel, egui::Color32::BLACK, "the cell is not black");
    }

    /// Write the map of every area as a picture, so it can be looked at.
    ///
    /// The pictures are written into `target/frontend-preview`.
    #[test]
    #[ignore]
    fn write_the_maps_of_the_areas() {
        let root = crate::game::tests::game_root();
        let folder = PathBuf::from("target/frontend-preview");
        for area in AREAS {
            let sty_data =
                std::fs::read(root.join(format!("data/{area}.sty"))).expect("the style file");
            let gmp_data =
                std::fs::read(root.join(format!("data/{area}.gmp"))).expect("the map file");
            let sty = crate::sty::StyFile::parse(&sty_data).expect("the style file parses");
            let map = parse_gmp(&gmp_data).expect("the map file parses");
            let pal_data = sty.extract_palette_data();
            let tiles = sty.parse_tiles(&pal_data).expect("the tiles parse");
            for (style, name) in [(MapStyle::Surfaces, "surfaces"), (MapStyle::Tiles, "tiles")] {
                let area_map = AreaMap::build(&map, &tiles, &sty.tile_groups, style);
                let path = folder.join(format!("map_{area}_{name}.png"));
                write_png(&path, MAP_CELLS, MAP_CELLS, area_map.image().as_raw());
            }
        }
    }
}
