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
//! The respect of a gang is the number of the player in the gang: the kills
//! of the members of a gang make it smaller (`Gang::
//! ApplyKillRespectChange_4BEF70`), a gang is angry about the player when
//! the respect is under -19 and its members carry their weapons by the
//! respect (`Gang::GetCurrentWeapon_4BF0C0`).  The bars of the respect of
//! the HUD are drawn in `src/renderer/gang_hud.rs`.
//!
//! What is *not* here: the missions of a gang and its phone (they need the
//! mission scripts, which the rebuild does not run).

use crate::map::{GmpMap, GmpZone, GANG_ZONE_TYPE};
use crate::scr::{ScrGangInfo, ScrGangKillReaction};

/// One gang of the level (`Gang`, reG2 `Source/Gang.hpp`).
#[derive(Debug, Clone, PartialEq)]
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
    /// Whether a kill of a member of the gang moves the respect of the
    /// gangs (`Gang::mKillAffectsRespect`).
    ///
    /// The flag stands false from the constructor of the engine
    /// (`Gang::Gang`): a `SET_GANG_RESPECT` command sets it on both gangs
    /// it names, and `Ped::ApplyGangRespectForKill_46F680` answers a kill
    /// only for a gang whose flag stands.  A gang the script never names
    /// in a reaction therefore neither loses respect for its killed
    /// members nor gains any for the kills of the others.
    pub kill_affects_respect: bool,
    /// The position of the gang's info phone (`Gang::mInfoPhoneX/Y/Z`): the
    /// place the gang's HUD arrow points (`Hud_Arrow` info-phone target).
    /// A height of 255.0 still means "snap to the ground" (resolved when
    /// the arrow is drawn).
    pub info_phone: (f32, f32, f32),
    /// The car of the gang (`Gang::mGangCarModel`).
    pub car_model: u16,
    /// The remap of the cars of the gang (`Gang::mGangCarRemap`); 255 gives
    /// the car its own palette (`SetPaletteSprites_420700`).
    pub car_remap: i16,
    /// The respect of the gang for the player (`Gang::mRespect[0]`, -100..100).
    ///
    /// `Gang::IncrementRespect_4BEE50` and `Gang::DecrementRespect_4BEEA0`
    /// keep it in those bounds; the gang is angry about the player when the
    /// respect is under -19 (`Gang::IsRespectNegativeForPlayer_4BEF10`).
    /// `mHasHighRespect` is set from 80 up (`Hud_GangRespectBars`).
    pub respect: i8,
    /// How the other gangs react to a kill of a member of this gang
    /// (`Gang::mGangKillReaction`, indexed by the gang of the pool):
    /// every other gang gains `amount * reaction` of respect for the
    /// player when a member of this gang is killed (`Gang::
    /// ApplyKillRespectChange_4BEF70`).
    ///
    /// The level script sets the values when it declares the gangs
    /// (`SET_GANG_RESPECT`): in the shipped levels a cycle of three
    /// gangs, each gaining respect for a kill of the next - killing the
    /// members of one gang raises the respect of another, besides
    /// lowering the respect of the gang of the victim.
    pub kill_reactions: [i8; 10],
}

impl Gang {
    /// The weapon the members of the gang carry (`Gang::
    /// GetCurrentWeapon_4BF0C0`).
    ///
    /// The hate weapon at the respect -100, the angry weapon from -60 down
    /// and the basic weapon above it:
    ///
    /// ```text
    /// if (mRespect[0] == -100) return mHateWeapon;
    /// if (mRespect[0] > -60) return mBasicWeapon;
    /// else return mAngryWeapon;
    /// ```
    ///
    /// The hate weapon is for the player the gang hates, the angry weapon
    /// for the player it is angry about and the basic weapon for every other
    /// player.  A weapon number the game does not know (the almas of
    /// `ste` carry the number 28, which is no `weapon_type`) gives a gang
    /// without a weapon.
    ///
    /// Difference with the engine: `GetCurrentWeapon_4BF0C0` also returns
    /// the basic weapon when the gang is `mAlwaysBasicWeapon`, which
    /// `Char_Pool.cpp` sets on the first armed member of a gang that
    /// spawns; after that the gang never reaches its angry or its hate
    /// weapon.  The rebuild keeps the weapon of the respect, which is what
    /// the command of the level script means.
    pub fn current_weapon(&self) -> Option<u8> {
        let weapon = if self.respect == -100 {
            self.weapons[2]
        } else if self.respect > ANGRY_RESPECT {
            self.weapons[0]
        } else {
            self.weapons[1]
        };
        crate::weapons::WeaponType::from_index(weapon).map(|_| weapon)
    }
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
    pub fn of_level(
        zones: &[GmpZone],
        infos: &[ScrGangInfo],
        reactions: &[ScrGangKillReaction],
        names: &[(i16, String)],
    ) -> Gangs {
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
                kill_affects_respect: false,
                info_phone: (0.0, 0.0, 0.0),
                car_model: 0,
                car_remap: 0,
                respect: 0,
                kill_reactions: [0; 10],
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
            gang.info_phone = info.info_phone;
            gang.car_model = info.car_model;
            gang.car_remap = info.car_remap;
        }
        // The kill reactions of the script (`SET_GANG_RESPECT`): each
        // command stores its value in the reactions of the gang it names
        // (the victim-to-be of the reactions), indexed by the pool index
        // of the other gang (the gainer), and marks both gangs as
        // affected by kills (`SetKillAffectsRespect`).
        let name_of = |id: u16| {
            names
                .iter()
                .find(|(index, _)| *index as u16 == id)
                .map(|(_, name)| name.clone())
        };
        for reaction in reactions {
            let (Some(victim_name), Some(gainer_name)) =
                (name_of(reaction.victim), name_of(reaction.gainer))
            else {
                continue;
            };
            let (Some(victim_idx), Some(gainer_idx)) = (
                gangs.iter().position(|gang| gang.name == victim_name),
                gangs.iter().position(|gang| gang.name == gainer_name),
            ) else {
                continue;
            };
            if gainer_idx < gangs[victim_idx].kill_reactions.len() {
                gangs[victim_idx].kill_reactions[gainer_idx] = reaction.value;
            }
            gangs[victim_idx].kill_affects_respect = true;
            gangs[gainer_idx].kill_affects_respect = true;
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

    /// The gang with the given name, ready to be changed.
    pub fn by_name_mut(&mut self, name: &str) -> Option<&mut Gang> {
        self.0
            .iter_mut()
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

    /// Set how the gang at the pool index `gang_idx` reacts to a kill of a
    /// member of the named gang (`Gang::SetGangKillReaction_4BEF50`, set by
    /// the mission script command `SET_GANG_KILL_REACTION`).
    pub fn set_kill_reaction(&mut self, gang_name: &str, gang_idx: usize, value: i8) {
        // The command marks both gangs as affected by kills
        // (`SetKillAffectsRespect` on both gangs of the command).
        let Some(idx) = self
            .0
            .iter()
            .position(|gang| gang.name.eq_ignore_ascii_case(gang_name))
        else {
            return;
        };
        self.0[idx].kill_affects_respect = true;
        if gang_idx < self.0.len() {
            self.0[gang_idx].kill_affects_respect = true;
            if gang_idx < self.0[idx].kill_reactions.len() {
                self.0[idx].kill_reactions[gang_idx] = value;
            }
        }
    }

    /// Move the respect of the named gang by `delta`
    /// (`Gang::IncrementRespect_4BEE50` / `DecrementRespect_4BEEA0` for
    /// a positive/negative change): clamped to -100..=100.
    pub fn adjust_respect(&mut self, gang_name: &str, delta: i32) {
        if let Some(gang) = self.by_name_mut(gang_name) {
            gang.respect = (gang.respect as i32 + delta).clamp(-100, 100) as i8;
        }
    }

    /// Set the respect of the named gang (`Gang::SetRespect_4BEE00`):
    /// clamped to -100..=100.
    pub fn set_respect(&mut self, gang_name: &str, value: i32) {
        if let Some(gang) = self.by_name_mut(gang_name) {
            gang.respect = value.clamp(-100, 100) as i8;
        }
    }

    /// The player killed `kills` members of a gang (`Gang::
    /// ApplyKillRespectChange_4BEF70`).
    ///
    /// `Ped::ApplyGangRespectForKill_46F680` gives five for a member that
    /// was shot down and one for a member that was run over by a car; the
    /// respect of the gang goes down by `kills * mKillRespectChange` and
    /// every other gang goes up by `kills * mGangKillReaction` of the
    /// victim gang (`Gang::kill_reactions`, set by the level script at
    /// load).  The engine answers a kill only for a gang whose
    /// `mKillAffectsRespect` stands (`Ped::ApplyGangRespectForKill` gates
    /// on `DoesKillAffectRespect`): a gang the script never names in a
    /// `SET_GANG_RESPECT` command neither loses respect for its killed
    /// members nor moves the respect of the others.
    pub fn apply_kill(&mut self, gang_name: &str, kills: i8) {
        let Some(victim_idx) = self.0.iter().position(|gang| gang.name == gang_name) else {
            return;
        };
        if !self.0[victim_idx].kill_affects_respect {
            return;
        }
        let kill_respect = self.0[victim_idx].kill_respect;
        let reactions = self.0[victim_idx].kill_reactions;
        // `Gang::DecrementRespect_4BEEA0`: the respect never goes under -100.
        self.0[victim_idx].respect = self.0[victim_idx]
            .respect
            .saturating_sub(kills.saturating_mul(kill_respect))
            .max(-100);
        // Every other gang gains `kills * mGangKillReaction[i]` of respect
        // (`Gang::ApplyKillRespectChange_4BEF70`): the engine wraps the
        // sum in an `s8` and sets 100 when it overflowed past the current
        // respect or past 100.
        for (index, gang) in self.0.iter_mut().enumerate() {
            if index == victim_idx {
                continue;
            }
            let change = kills.saturating_mul(reactions.get(index).copied().unwrap_or(0));
            let sum = gang.respect.wrapping_add(change);
            gang.respect = if sum < gang.respect || sum > 100 {
                100
            } else {
                sum
            };
        }
    }

    /// Whether the gang is angry about the player (`Gang::
    /// IsRespectNegativeForPlayer_4BEF10`: respect < -19).
    pub fn is_hostile(&self, name: &str) -> bool {
        self.by_name(name)
            .is_some_and(|gang| gang.respect <= HOSTILE_RESPECT)
    }

    /// Whether the two named gangs are hostile to each other (`Gang::
    /// IsHostileToGang_4BEDF0`, reG2 `Source/Gang.cpp:96`).
    ///
    /// `Gang::Init_4BED70` (reG2 `Source/Gang.cpp:84`) sets
    /// `mHostileToGang` to true for every gang of the pool, and nothing
    /// ever changes it: every gang is hostile to every other gang, and
    /// the members of the two hunt each other on sight
    /// (`Ped::IsPedAThreat_465D00`, reG2 `Source/Ped.cpp:1838`).  The
    /// same gang is never hostile to itself - its members leave each
    /// other alone.
    pub fn is_hostile_to_gang(&self, mine: &str, other: &str) -> bool {
        !mine.eq_ignore_ascii_case(other)
    }

    /// The names of the gangs that are angry about the player.
    ///
    /// `Gang::IsRespectNegativeForPlayer_4BEF10` over every gang of the
    /// pool; the members of those gangs hunt the player down
    /// (`Ped::IsPedAThreat_465D00`).
    pub fn hostile_names(&self) -> Vec<String> {
        self.0
            .iter()
            .filter(|gang| gang.respect <= HOSTILE_RESPECT)
            .map(|gang| gang.name.clone())
            .collect()
    }
}

/// The respect under which a gang is angry about the player
/// (`Gang::IsRespectNegativeForPlayer_4BEF10`).
pub const HOSTILE_RESPECT: i8 = -19;

/// The respect under which a gang carries its angry weapon instead of its
/// basic one (`Gang::GetCurrentWeapon_4BF0C0`: `mRespect[0] > -60`).
pub const ANGRY_RESPECT: i8 = -60;

/// The respect at which a gang carries its hate weapon
/// (`Gang::GetCurrentWeapon_4BF0C0`: `mRespect[0] == -100`).
pub const HATE_RESPECT: i8 = -100;

/// The respect a kill of a member of a gang costs the player when he shot
/// him down (`Ped::ApplyGangRespectForKill_46F680`).
pub const KILL_RESPECT_SHOT: i8 = 5;

/// The respect a kill of a member of a gang costs the player when he ran
/// him over with a car (`Ped::ApplyGangRespectForKill_46F680`).
pub const KILL_RESPECT_RUN_OVER: i8 = 1;

#[cfg(test)]
mod tests {
    use super::*;

    /// Every gang is hostile to every other gang (`Gang::Init_4BED70`,
    /// reG2 `Source/Gang.cpp:84`: `mHostileToGang` stands true for every
    /// gang of the pool and nothing changes it), and the same gang is no
    /// threat to itself.
    #[test]
    fn every_gang_is_hostile_to_every_other_gang() {
        let gang = |name: &str| Gang {
            name: name.to_string(),
            remap: 0,
            weapons: [0; 3],
            arrow_colour: 0,
            kill_respect: 0,
            kill_affects_respect: false,
            info_phone: (0.0, 0.0, 0.0),
            car_model: 0,
            car_remap: 0,
            respect: 0,
            kill_reactions: [0; 10],
        };
        let gangs = Gangs::of_list(vec![gang("yakuzagang"), gang("looniegang")]);
        assert!(
            gangs.is_hostile_to_gang("yakuzagang", "looniegang"),
            "every gang is hostile to every other gang"
        );
        assert!(
            gangs.is_hostile_to_gang("looniegang", "yakuzagang"),
            "and the other way around"
        );
        assert!(
            !gangs.is_hostile_to_gang("yakuzagang", "yakuzagang"),
            "the members of the same gang leave each other alone"
        );
        assert!(
            !gangs.is_hostile_to_gang("YAKUZAGANG", "yakuzagang"),
            "the names compare the way the gang pool compares them"
        );
    }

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
            let gangs = Gangs::of_level(
                &map.zones,
                &scr.gangs(),
                &scr.gang_kill_reactions(),
                &scr.strings(),
            );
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

    /// The weapon of a gang follows its respect (`Gang::
    /// GetCurrentWeapon_4BF0C0`).
    ///
    /// The rednecks of `ste` carry the pistol normally, the machine gun
    /// while they are angry and the molotov when they hate the player.
    #[test]
    fn the_weapon_of_a_gang_follows_its_respect() {
        // `SET_GANG_INFO` of the rednecks of `ste`.
        let mut gang = Gang {
            name: "redngang".to_string(),
            remap: 5,
            weapons: [0, 1, 4],
            arrow_colour: 4,
            kill_respect: 1,
            kill_affects_respect: true,
            info_phone: (0.0, 0.0, 0.0),
            car_model: 41,
            car_remap: 3,
            respect: 0,
            kill_reactions: [0; 10],
        };
        assert_eq!(gang.current_weapon(), Some(0), "the basic weapon");
        // `Gang::GetCurrentWeapon_4BF0C0`: the angry weapon from -60 down.
        gang.respect = -60;
        assert_eq!(gang.current_weapon(), Some(1), "the angry weapon");
        gang.respect = -59;
        assert_eq!(gang.current_weapon(), Some(0), "the basic weapon");
        // The hate weapon at -100.
        gang.respect = -100;
        assert_eq!(gang.current_weapon(), Some(4), "the hate weapon");
        gang.respect = -99;
        assert_eq!(gang.current_weapon(), Some(1), "still the angry weapon");
        // The almas of `ste` carry the number 28, which is no weapon of the
        // game, so they have none.
        let almas = Gang {
            name: "almagang".to_string(),
            remap: 22,
            weapons: [28, 28, 28],
            arrow_colour: 3,
            kill_respect: 0,
            kill_affects_respect: true,
            info_phone: (0.0, 0.0, 0.0),
            car_model: 70,
            car_remap: 0,
            respect: 0,
            kill_reactions: [0; 10],
        };
        assert_eq!(almas.current_weapon(), None, "no weapon of the game");
    }

    /// A kill of a member of a gang costs its respect
    /// (`Gang::ApplyKillRespectChange_4BEF70`).
    #[test]
    fn a_kill_costs_the_respect_of_the_gang() {
        let mut gangs = Gangs::of_list(vec![
            Gang {
                name: "yakuzagang".to_string(),
                remap: 13,
                weapons: [0; 3],
                arrow_colour: 2,
                kill_respect: 1,
                kill_affects_respect: true,
                info_phone: (0.0, 0.0, 0.0),
                car_model: 37,
                car_remap: 15,
                respect: 0,
                kill_reactions: [0; 10],
            },
            // The police of `ste`: a kill of a cop costs no respect.
            Gang {
                name: "poligang".to_string(),
                remap: 0,
                weapons: [0; 3],
                arrow_colour: 3,
                kill_respect: 0,
                kill_affects_respect: true,
                info_phone: (0.0, 0.0, 0.0),
                car_model: 70,
                car_remap: 0,
                respect: 0,
                kill_reactions: [0; 10],
            },
        ]);
        // A member that was shot down costs five (`Ped::
        // ApplyGangRespectForKill_46F680`).
        gangs.apply_kill("yakuzagang", KILL_RESPECT_SHOT);
        assert_eq!(gangs.by_name("yakuzagang").unwrap().respect, -5);
        gangs.apply_kill("yakuzagang", KILL_RESPECT_RUN_OVER);
        assert_eq!(gangs.by_name("yakuzagang").unwrap().respect, -6);
        // The respect never goes under -100 (`Gang::DecrementRespect_4BEEA0`).
        for _ in 0..40 {
            gangs.apply_kill("yakuzagang", KILL_RESPECT_SHOT);
        }
        assert_eq!(gangs.by_name("yakuzagang").unwrap().respect, -100);
        assert_eq!(
            gangs.by_name("poligang").unwrap().respect,
            0,
            "the police keep their respect"
        );
        // The gang is angry from -19 (`Gang::IsRespectNegativeForPlayer_4BEF10`).
        assert!(gangs.is_hostile("yakuzagang"), "the yakuza are angry");
        assert_eq!(gangs.hostile_names(), vec!["yakuzagang".to_string()]);
        let mut angry = gangs.clone();
        angry.by_name_mut("yakuzagang").unwrap().respect = HOSTILE_RESPECT;
        assert!(angry.is_hostile("yakuzagang"), "-19 is still angry");
        let mut calm = gangs.clone();
        calm.by_name_mut("yakuzagang").unwrap().respect = HOSTILE_RESPECT + 1;
        assert!(!calm.is_hostile("yakuzagang"), "-18 is friendly again");
    }

    /// A kill of a member of a gang makes the other gangs gain respect
    /// for the player by their reaction (`Gang::ApplyKillRespectChange`):
    /// the rednecks gain twice five when a yakuza is shot down; the
    /// respect never goes past 100.
    #[test]
    fn a_kill_gains_the_respect_of_reacting_gangs() {
        let mut gangs = Gangs::of_list(vec![
            Gang {
                name: "yakuzagang".to_string(),
                remap: 13,
                weapons: [0; 3],
                arrow_colour: 2,
                kill_respect: 1,
                kill_affects_respect: true,
                info_phone: (0.0, 0.0, 0.0),
                car_model: 37,
                car_remap: 15,
                respect: 0,
                kill_reactions: [0; 10],
            },
            Gang {
                name: "redngang".to_string(),
                remap: 5,
                weapons: [0, 1, 4],
                arrow_colour: 4,
                kill_respect: 1,
                kill_affects_respect: true,
                info_phone: (0.0, 0.0, 0.0),
                car_model: 41,
                car_remap: 3,
                respect: 95,
                kill_reactions: [0; 10],
            },
        ]);
        // The rednecks (the gang at the pool index 1) gain two of respect
        // per kill of a yakuza (`SET_GANG_KILL_REACTION`).
        gangs.set_kill_reaction("yakuzagang", 1, 2);
        gangs.apply_kill("yakuzagang", KILL_RESPECT_SHOT);
        assert_eq!(gangs.by_name("yakuzagang").unwrap().respect, -5);
        assert_eq!(
            gangs.by_name("redngang").unwrap().respect,
            100,
            "95 + 2*5 clamps at 100"
        );
    }

    /// A gang the script never names in a `SET_GANG_RESPECT` command is
    /// not affected by kills (`Gang::mKillAffectsRespect` stands false
    /// from the constructor; `Ped::ApplyGangRespectForKill_46F680` gates
    /// on it): its killed members move no respect at all, neither its own
    /// nor the other gangs', however the reactions stand.
    #[test]
    fn a_gang_unnamed_by_the_script_is_not_affected_by_kills() {
        let mut victim = Gang {
            name: "yakuzagang".to_string(),
            remap: 13,
            weapons: [0; 3],
            arrow_colour: 2,
            kill_respect: 1,
            kill_affects_respect: false,
            info_phone: (0.0, 0.0, 0.0),
            car_model: 37,
            car_remap: 15,
            respect: 10,
            kill_reactions: [0; 10],
        };
        victim.kill_reactions[1] = 2;
        let mut gangs = Gangs::of_list(vec![
            victim,
            Gang {
                name: "redngang".to_string(),
                remap: 5,
                weapons: [0, 1, 4],
                arrow_colour: 4,
                kill_respect: 1,
                kill_affects_respect: true,
                info_phone: (0.0, 0.0, 0.0),
                car_model: 41,
                car_remap: 3,
                respect: 20,
                kill_reactions: [0; 10],
            },
        ]);
        gangs.apply_kill("yakuzagang", KILL_RESPECT_SHOT);
        assert_eq!(
            gangs.by_name("yakuzagang").unwrap().respect,
            10,
            "the unnamed gang loses nothing"
        );
        assert_eq!(
            gangs.by_name("redngang").unwrap().respect,
            20,
            "and no other gang gains anything either"
        );
    }

    /// The kill reactions of the level script are loaded with the gangs
    /// (`SET_GANG_RESPECT`): killing the members of one gang of the cycle
    /// raises the respect of the next (`Gang::ApplyKillRespectChange`).
    #[test]
    fn the_kill_reactions_of_the_script_are_loaded() {
        let data = std::fs::read(crate::test_data::data_dir().join("wil.scr")).unwrap();
        let map_data = std::fs::read(crate::test_data::data_dir().join("wil.gmp")).unwrap();
        let scr = crate::scr::ScrFile::parse(&data).unwrap();
        let map = crate::map::parse_gmp(&map_data).unwrap();
        let mut gangs = Gangs::of_level(
            &map.zones,
            &scr.gangs(),
            &scr.gang_kill_reactions(),
            &scr.strings(),
        );
        // The cycle of `wil`: a kill of a loonie raises the zaibatsu, of a
        // yakuza the loonies, of a zaibatsu the yakuza - and every gang of
        // the cycle is marked as affected by kills.
        for name in ["looniegang", "yakuzagang", "zaibatsugang"] {
            let gang = gangs.by_name(name).unwrap_or_else(|| panic!("{name}"));
            assert!(gang.kill_affects_respect, "{name} is affected by kills");
        }
        let loonie_kill_respect = gangs.by_name("looniegang").unwrap().kill_respect;
        gangs.apply_kill("looniegang", KILL_RESPECT_SHOT);
        assert_eq!(
            gangs.by_name("looniegang").unwrap().respect,
            -KILL_RESPECT_SHOT * loonie_kill_respect,
            "the loonies lose their respect for the kill"
        );
        assert_eq!(
            gangs.by_name("zaibatsugang").unwrap().respect,
            KILL_RESPECT_SHOT,
            "the zaibatsu gain one per kill unit"
        );
        assert_eq!(
            gangs.by_name("yakuzagang").unwrap().respect,
            0,
            "the yakuza gain nothing for a kill of a loonie"
        );
    }
}
