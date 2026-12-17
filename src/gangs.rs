//! The gangs of a level.
//!
//! A gang belongs to a *zone* of the map: the maps put zones of the type
//! `gmp_zone_type::Gang_14` around the places of a gang, and the name of the
//! zone is the name of the gang.  `Map_0x370::AllocZones_4DFCA0` gives every
//! gang zone of the map a gang of its own, and `ScriptThread::
//! ApplyGangInfo_504830` fills in the remap, the weapons, the arrow colour
//! and the car of the gang the level script names (`SET_GANG_INFO1`,
//! `SET_GANG_INFO2`).
//!
//! The gangs of the three levels are the ones of the names: `wil` has the
//! yakuza, the zaibatsu and the loonies, `ste` the rednecks, the scientists,
//! the zaibatsu, the almas and the police, and `bil` the krishna, the
//! zaibatsu, the russians and the islas.  The zone of a gang is where its
//! members walk (`Char_Pool::SpawnPedestrianAt_46E380`) and where its cars
//! drive (`CarManager::SelectTrafficCarModel_444AB0`).
//!
//! What is *not* here: the respect of a gang, its missions, its phone and
//! the arrows of the HUD (they need the missions and the phones of the
//! script).

use crate::map::{GmpMap, GmpZone, GANG_ZONE_TYPE};
use crate::scr::ScrGangInfo;

/// One gang of the level (`Gang`, reG2 `Source/Gang.hpp`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gang {
    /// The name of the gang: the name of its zone of the map
    /// (`Gang::mName`, `Map_0x370::AllocZones_4DFCA0`).
    pub name: String,
    /// The remap of the members of the gang (`Gang::mRemap`).
    pub remap: u8,
    /// The weapons of the gang: the basic, the angry and the hate one
    /// (`Gang::mWeapon1..3`, `ScriptThread::ApplyGangInfo_504830`).
    pub weapons: [u8; 3],
    /// The colour of the gang on the map and on the HUD
    /// (`Gang::mArrowColour`).
    pub arrow_colour: u8,
    /// The respect a kill of a member gives (`Gang::mKillRespectChange`).
    ///
    /// A gang without a respect change has no car in the traffic
    /// (`CarManager::SpawnCarOnRoadNetwork_444A70`: `if (!pGang ||
    /// !pGang->HasKillRespectChange()) return false`).
    pub kill_respect: i8,
    /// The car of the gang (`Gang::mGangCarModel`).
    pub car_model: u16,
    /// The remap of the cars of the gang (`Gang::mGangCarRemap`); 255 gives
    /// the car its own palette (`SetPaletteSprites_420700`).
    pub car_remap: i16,
}

/// The gangs of the level.
#[derive(Debug, Clone, Default)]
pub struct Gangs(Vec<Gang>);

impl Gangs {
    /// The gangs of the list.
    pub fn of_list(list: Vec<Gang>) -> Gangs {
        Gangs(list)
    }

    /// The gangs of a map and of its script.
    ///
    /// `Map_0x370::AllocZones_4DFCA0` walks the zones of the map of the type
    /// [`GANG_ZONE_TYPE`] and gives every one of them a gang of its own, and
    /// `ScriptThread::ApplyGangInfo_504830` fills in the gang the command
    /// names.  The name of the command is the index of a string of the
    /// script, so `names` is the table of the strings
    /// ([`crate::scr::ScrFile::strings`]).
    pub fn of_level(zones: &[GmpZone], infos: &[ScrGangInfo], names: &[(i16, String)]) -> Gangs {
        let mut gangs: Vec<Gang> = Vec::new();
        // The gangs of the map zones, in the order of the map.
        for zone in zones.iter().filter(|zone| zone.zone_type == GANG_ZONE_TYPE) {
            if gangs.iter().any(|gang| gang.name == zone.name) {
                // Two zones of a gang are one gang (`GangPool::
                // AddGangForMapZone` only adds a gang whose name is new).
                continue;
            }
            gangs.push(Gang {
                name: zone.name.clone(),
                remap: 0,
                weapons: [0; 3],
                arrow_colour: 0,
                kill_respect: 0,
                car_model: 0,
                car_remap: 0,
            });
        }
        // The info of the script: the command names the gang by the index of
        // its name in the table of the strings.
        for info in infos {
            let Some((_, name)) = names.iter().find(|(index, _)| *index as u16 == info.name) else {
                continue;
            };
            let Some(gang) = gangs.iter_mut().find(|gang| gang.name == *name) else {
                continue;
            };
            gang.remap = info.remap;
            gang.weapons = info.weapons;
            gang.arrow_colour = info.arrow_colour;
            gang.kill_respect = info.kill_respect;
            gang.car_model = info.car_model;
            gang.car_remap = info.car_remap;
        }
        Gangs(gangs)
    }

    /// The gangs of the level.
    pub fn all(&self) -> &[Gang] {
        &self.0
    }

    /// The gang with the given name (`GangPool::FindGangByName_4BF170`).
    pub fn by_name(&self, name: &str) -> Option<&Gang> {
        self.0
            .iter()
            .find(|gang| gang.name.eq_ignore_ascii_case(name))
    }

    /// The gang of the zone at the tile (`Map_0x370::GetGangAtCoords_4DFB50`).
    ///
    /// The zone of the type [`GANG_ZONE_TYPE`] at the tile names the gang;
    /// a tile outside every gang zone has no gang.
    pub fn at(&self, map: &GmpMap, x: i32, y: i32) -> Option<&Gang> {
        let zone = map.zone_of_type_at(x, y, GANG_ZONE_TYPE)?;
        self.by_name(&zone.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The three levels give their gangs their remaps and their cars.
    #[test]
    fn the_levels_configure_their_gangs() {
        // (level, gang names, a gang name, its remap, its car)
        let cases = [
            (
                "wil",
                ["yakuzagang", "looniegang", "zaibatsugang"].as_slice(),
                "yakuzagang",
                13,
                37,
            ),
            (
                "ste",
                &["poligang", "zaibgang", "redngang", "almagang", "sciegang"],
                "sciegang",
                7,
                48,
            ),
            (
                "bil",
                &["krisgang", "islagang", "russgang", "zaibgang"],
                "russgang",
                10,
                10,
            ),
        ];
        for (level, names, gang_name, remap, car_model) in cases {
            let data = std::fs::read(crate::test_data::data_dir().join(format!("{level}.scr")))
                .unwrap_or_else(|e| panic!("{level}.scr: {e}"));
            let map_data = std::fs::read(crate::test_data::data_dir().join(format!("{level}.gmp")))
                .unwrap_or_else(|e| panic!("{level}.gmp: {e}"));
            let scr = crate::scr::ScrFile::parse(&data).unwrap();
            let map = crate::map::parse_gmp(&map_data).unwrap();
            let gangs = Gangs::of_level(&map.zones, &scr.gangs(), &scr.strings());
            let found: Vec<&str> = gangs.all().iter().map(|gang| gang.name.as_str()).collect();
            // The gangs come in the order of their zones in the map: the
            // engine moves the gangs the script configures to the front in
            // the order of its commands (`GangPool::SwapGangSlots_4BF230`),
            // which only the HUD and the arrows of the gangs would show.
            assert_eq!(found, names, "{level}: the gangs of the map zones");
            let gang = gangs
                .by_name(gang_name)
                .unwrap_or_else(|| panic!("{level}: {gang_name}"));
            assert_eq!(gang.remap, remap, "{level}: {gang_name} has its remap");
            assert_eq!(
                gang.car_model, car_model,
                "{level}: {gang_name} has its car"
            );
            assert!(gang.kill_respect != 0, "{level}: {gang_name} gives respect");
        }
    }

    /// A gang zone of the map gives its gang to the peds that walk there.
    #[test]
    fn the_gang_zone_names_its_gang() {
        let data = crate::test_data::data_dir().join("wil.gmp");
        let map = crate::map::parse_gmp(&std::fs::read(data).unwrap()).unwrap();
        let zones: Vec<&str> = map
            .zones
            .iter()
            .filter(|zone| zone.zone_type == GANG_ZONE_TYPE)
            .map(|zone| zone.name.as_str())
            .collect();
        // The three gang zones of Downtown are the yakuza, the zaibatsu and
        // the loonies.
        for name in ["yakuzagang", "zaibatsugang", "looniegang"] {
            assert!(zones.contains(&name), "wil: a zone of the {name}");
        }
    }
}
