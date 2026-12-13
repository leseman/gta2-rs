//! The route finder of the traffic (`RouteFinder`).
//!
//! The engine's `RouteFinder` (`Source/RouteFinder.cpp`) reads the junction
//! graph of the city from the `RGEN` chunk of the map file
//! (`RouteFinder::Load_RGEN_588B30`) and searches it for a route
//! (`InitSearch_589480`, `ExpandNode_5899C0`, `SearchToDest_589E20`,
//! `StoreRoute_589EB0`).  The traffic AI asks for a route
//! (`CarAI::GoToBlock_447CA0`) and reads the first two junctions of it to
//! plan the turn at the next junction
//! (`CarAI::PlanTurnAtNextJunction_447710`).
//!
//! **The junction graph is shipped with the map**: every map of the game
//! has the `RGEN` chunk (0x4426 bytes: 545 junctions, 545 horizontal and
//! 545 vertical segments and three counts).  There is no separate `.rgen`
//! file - the chunk is part of the `.gmp` file and the engine reads it
//! while it loads the map (`Map_0x370::load_rgen_4E94A0`).
//!
//! The port keeps the quirks of the engine, because they decide which
//! route a car takes:
//!
//! * the search is **not** a textbook A*: the cost of a node is the cost of
//!   its parent plus the length of the link plus the distance of the node
//!   to the destination, so the distance is counted again at every step
//!   (`NewChildNode_5892F0`);
//! * a junction is marked as visited when it is put into the open list and
//!   is never opened again (`InsertIntoOpenList_589420`), so a cheaper
//!   route to a junction that is already in the list is ignored;
//! * the neighbours are tried in the order north, south, west, east
//!   (`ExpandNode_5899C0`);
//! * the open list is a sorted linked list whose equal costs have their own
//!   order (`InsertIntoOpenList_589420`).
//!
//! The arrow directions of the engine have two numberings that swap left
//! and right (`gmp_arrow_direction` and `road_direction` in
//! `Source/map_0x370.hpp`); the port keeps them apart.

use crate::map::{GmpMap, RouteGraph, RouteJunction, RouteLink};

/// The arrow type of a search (`gmp_arrow_type`).
///
/// 1 = the green arrows, 2 = the red arrows, 3 = both.
pub(in crate::renderer) const ARROW_GREEN: u8 = 1;

/// The red arrows of a search (`gmp_arrow_type::red_2`).
pub(in crate::renderer) const ARROW_RED: u8 = 2;

/// The green and the red arrows of a search (`gmp_arrow_type::green_or_red_3`).
pub(in crate::renderer) const ARROW_GREEN_OR_RED: u8 = 3;

/// The direction of the map arrows (`gmp_arrow_direction`).
///
/// 1 = up, 2 = down, 3 = left, 4 = right.
pub(in crate::renderer) mod arrow_direction {
    pub(in crate::renderer) const UP: u8 = 1;
    pub(in crate::renderer) const DOWN: u8 = 2;
    pub(in crate::renderer) const LEFT: u8 = 3;
    pub(in crate::renderer) const RIGHT: u8 = 4;
}

/// The green arrow bits (`block_arrow`).
mod green {
    pub(super) const LEFT: u8 = 0x01;
    pub(super) const RIGHT: u8 = 0x02;
    pub(super) const UP: u8 = 0x04;
    pub(super) const DOWN: u8 = 0x08;
}

/// The red arrow bits (`block_arrow`).
mod red {
    pub(super) const LEFT: u8 = 0x10;
    pub(super) const RIGHT: u8 = 0x20;
    pub(super) const UP: u8 = 0x40;
    pub(super) const DOWN: u8 = 0x80;
}

/// `RouteFinder::HasBlockDesiredArrow_588CA0`.
///
/// Does the block have the wanted arrow?  The arrow type says whether the
/// green or the red arrows count.
pub(in crate::renderer) fn has_block_desired_arrow(
    arrows: u8,
    arrow_type: u8,
    direction: u8,
) -> bool {
    let (green_mask, red_mask) = match direction {
        arrow_direction::UP => (green::UP, red::UP),
        arrow_direction::DOWN => (green::DOWN, red::DOWN),
        arrow_direction::LEFT => (green::LEFT, red::LEFT),
        arrow_direction::RIGHT => (green::RIGHT, red::RIGHT),
        _ => return false,
    };
    match arrow_type {
        ARROW_GREEN => arrows & green_mask != 0,
        ARROW_RED => arrows & red_mask != 0,
        ARROW_GREEN_OR_RED => arrows & (green_mask | red_mask) != 0,
        _ => false,
    }
}

/// A node of the search (`RouteFinder::RouteSearchNode`).
#[derive(Debug, Clone)]
struct SearchNode {
    /// The junction of the node (`mJunctionIdx`).
    junction: u16,
    /// The cost of the node (`mCost`).
    cost: i32,
    /// Is the node expanded (`mExpanded`)?
    expanded: bool,
    /// The node this one came from (`mpParent`).
    parent: Option<usize>,
}

/// The route finder of the traffic (`RouteFinder`).
///
/// The finder holds the junction graph of the map and the state of the
/// search; a search is run from a place to another and gives the list of
/// the junctions the car drives through.
pub(in crate::renderer) struct RouteFinder<'a> {
    /// The junction graph of the map (`mJunctions`, `mHorzSegments`,
    /// `mVertSegments`).
    graph: &'a RouteGraph,
    /// The map with the arrows of the blocks.
    map: &'a GmpMap,
    /// The nodes of the search (`mNodes`).
    nodes: Vec<SearchNode>,
    /// The junctions that are already in the open list (`mVisited`).
    visited: Vec<bool>,
    /// The open list (`mOpenList`), sorted by the cost.
    open: Vec<usize>,
    /// The junction the search starts at (`mStartIdx`).
    start_idx: u16,
    /// The junction the search looks for (`mDestIdx`).
    dest_idx: u16,
    /// The node of the junction that is off the screen
    /// (`SearchUntilOffScreen_589E70`).
    off_screen_node: Option<usize>,
}

impl<'a> RouteFinder<'a> {
    /// A finder for the junction graph of a map.
    pub(in crate::renderer) fn new(graph: &'a RouteGraph, map: &'a GmpMap) -> Self {
        let visited = vec![false; graph.junctions.len()];
        RouteFinder {
            graph,
            map,
            nodes: Vec::new(),
            visited,
            open: Vec::new(),
            start_idx: 0,
            dest_idx: 0,
            off_screen_node: None,
        }
    }

    /// The junction at an index, if there is one.
    pub(in crate::renderer) fn junction(&self, index: u16) -> Option<&RouteJunction> {
        self.graph.junctions.get(index as usize)
    }

    /// Does the map have a junction graph at all?
    pub(in crate::renderer) fn is_empty(&self) -> bool {
        self.graph.junctions.is_empty()
    }

    /// `RouteFinder::FindHorzSegmentJunction_588E60`.
    ///
    /// The junction at the end of the horizontal segment the point is on.
    /// The left arrow of the block decides which end of the segment the
    /// junction is.
    fn find_horz_segment_junction(
        &self,
        x: u8,
        y: u8,
        z: i32,
        is_dest: bool,
        arrow_type: u8,
    ) -> u16 {
        let Some(block) = self.map.block_at(x as i32, y as i32, z) else {
            return 0;
        };
        let has_arrow = has_block_desired_arrow(block.arrows, arrow_type, arrow_direction::LEFT);
        for segment in &self.graph.horz_segments {
            if !segment.contains_point(x, y) {
                continue;
            }
            return if is_dest {
                if has_arrow {
                    segment.junction1
                } else {
                    segment.junction2
                }
            } else if has_arrow {
                segment.junction2
            } else {
                segment.junction1
            };
        }
        0
    }

    /// `RouteFinder::FindVertSegmentJunction_588F30`.
    ///
    /// The junction at the end of the vertical segment the point is on.
    /// The up arrow of the block decides which end of the segment the
    /// junction is.
    fn find_vert_segment_junction(
        &self,
        x: u8,
        y: u8,
        z: i32,
        is_dest: bool,
        arrow_type: u8,
    ) -> u16 {
        let Some(block) = self.map.block_at(x as i32, y as i32, z) else {
            return 0;
        };
        let has_arrow = has_block_desired_arrow(block.arrows, arrow_type, arrow_direction::UP);
        for segment in &self.graph.vert_segments {
            if !segment.contains_point(x, y) {
                continue;
            }
            return if is_dest {
                if has_arrow {
                    segment.junction1
                } else {
                    segment.junction2
                }
            } else if has_arrow {
                segment.junction2
            } else {
                segment.junction1
            };
        }
        0
    }

    /// `RouteFinder::FindSegmentJunction_589000`.
    ///
    /// The junction of the segment the point is on.  A block with a
    /// vertical arrow is on a vertical segment, a block with a horizontal
    /// arrow on a horizontal one; the vertical one has the priority.
    fn find_segment_junction(&self, x: u8, y: u8, z: i32, is_dest: bool, arrow_type: u8) -> u16 {
        let Some(block) = self.map.block_at(x as i32, y as i32, z) else {
            return 0;
        };
        if has_block_desired_arrow(block.arrows, arrow_type, arrow_direction::UP)
            || has_block_desired_arrow(block.arrows, arrow_type, arrow_direction::DOWN)
        {
            return self.find_vert_segment_junction(x, y, z, is_dest, arrow_type);
        }
        if has_block_desired_arrow(block.arrows, arrow_type, arrow_direction::LEFT)
            || has_block_desired_arrow(block.arrows, arrow_type, arrow_direction::RIGHT)
        {
            return self.find_horz_segment_junction(x, y, z, is_dest, arrow_type);
        }
        0
    }

    /// The distance of a junction to the destination (`h` of the search).
    ///
    /// The engine measures the distance between the corners of the junctions
    /// (`NewChildNode_5892F0`).
    fn distance_to_dest(&self, junction: u16) -> i32 {
        let Some(target) = self.junction(self.dest_idx) else {
            return 0;
        };
        let Some(source) = self.junction(junction) else {
            return 0;
        };
        (source.min_x as i32 - target.min_x as i32).abs()
            + (source.min_y as i32 - target.min_y as i32).abs()
    }

    /// `RouteFinder::NewStartNode_589390`.
    fn new_start_node(&mut self, junction: u16) -> usize {
        let cost = self.distance_to_dest(junction);
        self.nodes.push(SearchNode {
            junction,
            cost,
            expanded: false,
            parent: None,
        });
        self.nodes.len() - 1
    }

    /// `RouteFinder::NewChildNode_5892F0`.
    ///
    /// The cost of the child is the cost of its parent plus the length of
    /// the link plus the distance of the child to the destination - the
    /// distance is counted again at every step, which is why the search is
    /// no A*.
    fn new_child_node(&mut self, parent: usize, junction: u16, step_cost: u8) -> usize {
        let distance = self.distance_to_dest(junction);
        let cost = self.nodes[parent].cost + step_cost as i32 + distance;
        self.nodes.push(SearchNode {
            junction,
            cost,
            expanded: false,
            parent: Some(parent),
        });
        self.nodes.len() - 1
    }

    /// `RouteFinder::InsertIntoOpenList_589420`.
    ///
    /// The open list is sorted by the cost and the junction of the node is
    /// marked as visited - a junction is never opened a second time.
    fn insert_into_open_list(&mut self, node: usize) {
        let junction = self.nodes[node].junction as usize;
        if junction < self.visited.len() {
            self.visited[junction] = true;
        }
        let cost = self.nodes[node].cost;
        let head_cost = self
            .open
            .first()
            .map(|&first| self.nodes[first].cost)
            .unwrap_or(i32::MAX);
        if cost < head_cost {
            self.open.insert(0, node);
            return;
        }
        // The list walks while the *next* node is cheaper than the new one,
        // so a node of the same cost goes behind the one it ties with.
        let mut index = 0;
        while index + 1 < self.open.len() && self.nodes[self.open[index + 1]].cost < cost {
            index += 1;
        }
        self.open.insert(index + 1, node);
    }

    /// `RouteFinder::AddChildNode_589990`.
    fn add_child_node(&mut self, parent: usize, junction: u16, step_cost: u8) -> usize {
        let child = self.new_child_node(parent, junction, step_cost);
        self.insert_into_open_list(child);
        child
    }

    /// `RouteFinder::GetFirstUnexpandedNode_589E00`.
    fn first_unexpanded_node(&self) -> Option<usize> {
        self.open
            .iter()
            .copied()
            .find(|&node| !self.nodes[node].expanded)
    }

    /// `RouteFinder::ExpandNode_5899C0`.
    ///
    /// The neighbours are tried in the order north, south, west, east.  A
    /// neighbour is used when it was not visited, when the link is open and
    /// when the junction is usable with the wanted arrows.
    ///
    /// The rebuild uses the search of the off-screen route, but the search
    /// to a destination of the engine is ported as well (the tests use it).
    #[allow(dead_code)]
    fn expand_node(&mut self, node: usize, arrow_type: u8) -> bool {
        let Some(junction) = self.junction(self.nodes[node].junction) else {
            return false;
        };
        let links = [junction.north, junction.south, junction.west, junction.east];
        self.nodes[node].expanded = true;
        for link in links {
            if !link.enabled {
                continue;
            }
            let target = link.target as usize;
            if target < self.visited.len() && self.visited[target] {
                continue;
            }
            let Some(target_junction) = self.junction(link.target) else {
                continue;
            };
            if !target_junction.is_usable_with_arrow_type(arrow_type) {
                continue;
            }
            let child = self.add_child_node(node, link.target, link.length);
            if self.nodes[child].junction == self.dest_idx {
                return true;
            }
        }
        false
    }

    /// `RouteFinder::InitSearch_589480`.
    ///
    /// Looks for the junctions of the start and of the destination and
    /// makes the first node of the search.
    #[allow(dead_code)]
    fn init_search(&mut self, start: (u8, u8, i32), dest: (u8, u8, i32), arrow_type: u8) -> bool {
        self.nodes.clear();
        self.open.clear();
        for visited in self.visited.iter_mut() {
            *visited = false;
        }
        let (start_x, start_y, start_z) = start;
        let (dest_x, dest_y, dest_z) = dest;

        let mut start_idx =
            self.find_segment_junction(start_x, start_y, start_z, false, arrow_type);
        if start_idx == 0 {
            start_idx = self.find_segment_junction(start_x, start_y, start_z, true, arrow_type);
        }
        let initial_idx = start_idx;
        // The junction has to cover the start; if it does not, the other
        // end of the segment is the start.
        let covers = self
            .junction(start_idx)
            .is_some_and(|junction| junction.contains_point(start_x, start_y));
        if !covers {
            start_idx = self.find_segment_junction(start_x, start_y, start_z, true, arrow_type);
        }
        let dest_idx = self.find_segment_junction(dest_x, dest_y, dest_z, true, arrow_type);
        if dest_idx == start_idx {
            start_idx = initial_idx;
        }
        if start_idx == 0 || dest_idx == 0 {
            return false;
        }
        self.start_idx = start_idx;
        self.dest_idx = dest_idx;
        self.new_start_node(start_idx);
        // The empty junction is never used.
        if !self.visited.is_empty() {
            self.visited[0] = true;
        }
        self.open.push(0);
        if (start_idx as usize) < self.visited.len() {
            self.visited[start_idx as usize] = true;
        }
        true
    }

    /// `RouteFinder::SearchToDest_589E20`.
    #[allow(dead_code)]
    fn search_to_dest(&mut self, arrow_type: u8) -> bool {
        if self
            .open
            .first()
            .is_some_and(|&node| self.nodes[node].junction == self.dest_idx)
        {
            return true;
        }
        while let Some(node) = self.first_unexpanded_node() {
            if self.expand_node(node, arrow_type) {
                return true;
            }
        }
        false
    }

    /// `RouteFinder::StoreRoute_589EB0`.
    ///
    /// The junctions of the route, from the start to the destination.
    #[allow(dead_code)]
    fn store_route(&self) -> Vec<u16> {
        let Some(last) = self.nodes.len().checked_sub(1) else {
            return Vec::new();
        };
        let mut route = Vec::new();
        let mut node = Some(last);
        while let Some(current) = node {
            route.push(self.nodes[current].junction);
            node = self.nodes[current].parent;
        }
        route.reverse();
        route
    }

    /// `RouteFinder::DoStartRoute_58A0D0`: find a route from one place to
    /// another.
    ///
    /// The places are tiles of the map with their level.  The result is the
    /// list of the junctions the car drives through.
    #[allow(dead_code)]
    pub(in crate::renderer) fn start_route(
        &mut self,
        start: (u8, u8, i32),
        dest: (u8, u8, i32),
        arrow_type: u8,
    ) -> Option<Vec<u16>> {
        if self.graph.junctions.is_empty() {
            return None;
        }
        if !self.init_search(start, dest, arrow_type) {
            return None;
        }
        if !self.search_to_dest(arrow_type) {
            return None;
        }
        let route = self.store_route();
        if route.is_empty() {
            None
        } else {
            Some(route)
        }
    }

    /// `RouteFinder::GetDirectionToJunction_5885C0`.
    ///
    /// The direction from a junction to another one, in the numbering of
    /// the map arrows: 1 = up, 2 = down, 4 = right and 3 = west.
    pub(in crate::renderer) fn direction_to_junction(&self, from: u16, to: u16) -> u8 {
        let Some(junction) = self.junction(from) else {
            return 0;
        };
        if junction.north.target == to {
            return arrow_direction::UP;
        }
        if junction.south.target == to {
            return arrow_direction::DOWN;
        }
        if junction.east.target == to {
            return arrow_direction::RIGHT;
        }
        arrow_direction::LEFT
    }

    /// `RouteFinder::InitSearchWithDirection_5895C0`.
    ///
    /// The search starts at the junction of the point and its first step
    /// goes into the given direction.
    ///
    /// **The rebuild takes the first step in the direction the car drives.**
    /// The rule of the engine is the rule of the spawner: the route of the
    /// engine leads *back* to the camera, because the engine stores the
    /// route reversed (`StoreRouteReversed_589F70`) and spawns the car at
    /// the far end of it (`CarManager::SpawnCarOnRoadNetwork`,
    /// `Car.cpp:1195`).  The rebuild uses the route to plan the turn at the
    /// next junction, so the route has to lead the way the car drives: the
    /// first link is the one in the direction of the car, then the turn to
    /// the right, the turn to the left and the way back.
    fn init_search_with_direction(
        &mut self,
        x: u8,
        y: u8,
        z: i32,
        arrow_type: u8,
        direction: u8,
    ) -> bool {
        self.nodes.clear();
        self.open.clear();
        self.off_screen_node = None;
        for visited in self.visited.iter_mut() {
            *visited = false;
        }
        let mut start_idx = self.find_segment_junction(x, y, z, false, arrow_type);
        if start_idx == 0 {
            start_idx = self.find_segment_junction(x, y, z, true, arrow_type);
        }
        if start_idx == 0 {
            return false;
        }
        let covers = self
            .junction(start_idx)
            .is_some_and(|junction| junction.contains_point(x, y));
        if !covers {
            start_idx = self.find_segment_junction(x, y, z, true, arrow_type);
        }
        if start_idx == 0 {
            return false;
        }
        self.start_idx = start_idx;
        self.new_start_node(start_idx);
        self.visited[0] = true;
        self.open.push(0);
        self.visited[start_idx as usize] = true;

        // The start node is expanded at once, in the wanted direction.
        self.nodes[0].expanded = true;
        let Some(junction) = self.junction(start_idx).copied() else {
            return false;
        };
        let (north, south, east, west) = (
            junction.north.target,
            junction.south.target,
            junction.east.target,
            junction.west.target,
        );
        let child = match direction {
            arrow_direction::UP => {
                if north != 0 {
                    Some((north, junction.north.length))
                } else if east != 0 {
                    Some((east, junction.east.length))
                } else if west != 0 {
                    Some((west, junction.west.length))
                } else {
                    Some((south, junction.south.length))
                }
            }
            arrow_direction::DOWN => {
                if south != 0 {
                    Some((south, junction.south.length))
                } else if east != 0 {
                    Some((east, junction.east.length))
                } else if west != 0 {
                    Some((west, junction.west.length))
                } else {
                    Some((north, junction.north.length))
                }
            }
            arrow_direction::RIGHT => {
                if east != 0 {
                    Some((east, junction.east.length))
                } else if south != 0 {
                    Some((south, junction.south.length))
                } else if north != 0 {
                    Some((north, junction.north.length))
                } else {
                    Some((west, junction.west.length))
                }
            }
            _ => {
                if west != 0 {
                    Some((west, junction.west.length))
                } else if south != 0 {
                    Some((south, junction.south.length))
                } else if north != 0 {
                    Some((north, junction.north.length))
                } else {
                    Some((east, junction.east.length))
                }
            }
        };
        if let Some((target, length)) = child {
            self.add_child_node(0, target, length);
        }
        true
    }

    /// Is the junction off the screen? (`RouteFinder::ExpandNodeUnlessOffScreen_589BB0`)
    ///
    /// The engine asks the game whether the four corners of the junction
    /// are on the screen; the junction is off the screen when none of them
    /// is.
    fn junction_off_screen(&self, junction: &RouteJunction, view: (f32, f32, f32, f32)) -> bool {
        let (min_x, min_y, max_x, max_y) = view;
        let corners = [
            (junction.min_x as f32, junction.min_y as f32),
            (junction.max_x as f32, junction.min_y as f32),
            (junction.min_x as f32, junction.max_y as f32),
            (junction.max_x as f32, junction.max_y as f32),
        ];
        corners
            .iter()
            .all(|(x, y)| !(*x >= min_x && *x <= max_x && *y >= min_y && *y <= max_y))
    }

    /// `RouteFinder::SearchUntilOffScreen_589E70`.
    ///
    /// The search walks the junctions until it finds one that is off the
    /// screen.
    fn search_until_off_screen(&mut self, arrow_type: u8, view: (f32, f32, f32, f32)) -> bool {
        while let Some(node) = self.first_unexpanded_node() {
            let Some(junction) = self.junction(self.nodes[node].junction).copied() else {
                break;
            };
            if self.junction_off_screen(&junction, view) {
                self.off_screen_node = Some(node);
                return true;
            }
            self.nodes[node].expanded = true;
            let links = [junction.north, junction.south, junction.west, junction.east];
            for link in links {
                if !link.enabled {
                    continue;
                }
                let target = link.target as usize;
                if target < self.visited.len() && self.visited[target] {
                    continue;
                }
                let Some(target_junction) = self.junction(link.target) else {
                    continue;
                };
                if !target_junction.is_usable_with_arrow_type(arrow_type) {
                    continue;
                }
                self.add_child_node(node, link.target, link.length);
            }
        }
        false
    }

    /// `RouteFinder::FindOffScreenRoute_58A130`.
    ///
    /// A route from the point to a junction that is off the screen.  The
    /// result is the list of the junctions, from the start to the end.
    pub(in crate::renderer) fn find_off_screen_route(
        &mut self,
        x: u8,
        y: u8,
        z: i32,
        arrow_type: u8,
        direction: u8,
        view: (f32, f32, f32, f32),
    ) -> Option<Vec<u16>> {
        if !self.init_search_with_direction(x, y, z, arrow_type, direction) {
            return None;
        }
        if !self.search_until_off_screen(arrow_type, view) {
            return None;
        }
        // The route from the junction that is off the screen back to the
        // start (the engine's `StoreRouteReversed`).
        let mut route = Vec::new();
        let mut node = self.off_screen_node;
        while let Some(current) = node {
            route.push(self.nodes[current].junction);
            node = self.nodes[current].parent;
        }
        route.reverse();
        if route.is_empty() {
            None
        } else {
            Some(route)
        }
    }
}

/// The direction of a road direction in the numbering of the map arrows.
///
/// `road_direction` (1 = up, 2 = down, 3 = right, 4 = left) and
/// `gmp_arrow_direction` (1 = up, 2 = down, 3 = left, 4 = right) swap left
/// and right.
#[allow(dead_code)]
pub(in crate::renderer) fn arrow_direction_of_road_direction(road_direction: u8) -> u8 {
    match road_direction {
        1 => arrow_direction::UP,
        2 => arrow_direction::DOWN,
        4 => arrow_direction::LEFT,
        3 => arrow_direction::RIGHT,
        _ => 0,
    }
}

/// The road direction of a direction of the map arrows.
///
/// The inverse of [`arrow_direction_of_road_direction`].
pub(in crate::renderer) fn road_direction_of_arrow_direction(arrow_direction: u8) -> u8 {
    match arrow_direction {
        arrow_direction::UP => crate::renderer::traffic::arrows::ROAD_UP,
        arrow_direction::DOWN => crate::renderer::traffic::arrows::ROAD_DOWN,
        arrow_direction::LEFT => crate::renderer::traffic::arrows::ROAD_LEFT,
        arrow_direction::RIGHT => crate::renderer::traffic::arrows::ROAD_RIGHT,
        _ => 0,
    }
}

/// The link of a junction in a direction of the map arrows.
#[allow(dead_code)]
pub(in crate::renderer) fn link_in_direction(junction: &RouteJunction, direction: u8) -> RouteLink {
    match direction {
        arrow_direction::UP => junction.north,
        arrow_direction::DOWN => junction.south,
        arrow_direction::LEFT => junction.west,
        _ => junction.east,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::BlockInfo;

    /// A map with a road and a junction graph with one segment.
    fn test_map() -> GmpMap {
        let mut blocks = vec![BlockInfo {
            left: 0,
            right: 0,
            top: 0,
            bottom: 0,
            lid: 0,
            arrows: crate::renderer::traffic::arrows::BLOCK_ARROW_RIGHT,
            slope_type: 1,
        }];
        let mut columns = vec![None; 256 * 256];
        for y in 0..256i32 {
            for x in 0..256i32 {
                columns[y as usize * 256 + x as usize] = Some(crate::map::Column {
                    height: 1,
                    offset: 0,
                    block_ids: vec![0],
                });
            }
        }
        // The second block with the arrow of a vertical road.
        blocks.push(BlockInfo {
            left: 0,
            right: 0,
            top: 0,
            bottom: 0,
            lid: 0,
            arrows: crate::renderer::traffic::arrows::BLOCK_ARROW_DOWN,
            slope_type: 1,
        });
        for y in 0..=10i32 {
            columns[y as usize * 256 + 5] = Some(crate::map::Column {
                height: 1,
                offset: 0,
                block_ids: vec![1],
            });
        }
        GmpMap {
            base: vec![[0u16; 256]; 256],
            columns,
            blocks,
            lights: Vec::new(),
            tile_animations: Vec::new(),
            map_objects: Vec::new(),
            zones: Vec::new(),
            zone_info_indices: vec![0; 256 * 256],
            zone_infos: Vec::new(),
        }
    }

    /// A graph with two junctions and the segment between them.
    fn test_graph() -> RouteGraph {
        RouteGraph {
            junctions: vec![
                RouteJunction::default(),
                RouteJunction {
                    min_x: 5,
                    min_y: 0,
                    max_x: 5,
                    max_y: 9,
                    south: RouteLink {
                        target: 2,
                        length: 10,
                        enabled: true,
                    },
                    ..Default::default()
                },
                RouteJunction {
                    min_x: 5,
                    min_y: 10,
                    max_x: 5,
                    max_y: 10,
                    north: RouteLink {
                        target: 1,
                        length: 10,
                        enabled: true,
                    },
                    ..Default::default()
                },
            ],
            horz_segments: Vec::new(),
            vert_segments: vec![crate::map::RouteSegment {
                junction1: 1,
                junction2: 2,
                min_x: 5,
                min_y: 0,
                max_x: 5,
                max_y: 10,
            }],
        }
    }

    /// The route finder finds the junctions between the start and the
    /// destination.
    #[test]
    fn the_route_finds_the_junctions() {
        let map = test_map();
        let graph = test_graph();
        let mut finder = RouteFinder::new(&graph, &map);
        let route = finder
            .start_route((5, 0, 0), (5, 10, 0), ARROW_GREEN)
            .expect("a route to the south");
        assert_eq!(route, vec![1, 2]);
    }

    /// The route finder fails without a junction at the start.
    #[test]
    fn the_route_fails_without_a_junction() {
        let map = test_map();
        let graph = test_graph();
        let mut finder = RouteFinder::new(&graph, &map);
        assert!(finder
            .start_route((100, 100, 0), (5, 10, 0), ARROW_GREEN)
            .is_none());
    }

    /// The arrows of the map decide which junction a segment starts at.
    #[test]
    fn the_arrow_decides_the_end_of_the_segment() {
        // The block of the segment has the up arrow, so the junction at the
        // south end is the one the route starts at.
        assert!(has_block_desired_arrow(
            crate::renderer::traffic::arrows::BLOCK_ARROW_UP,
            ARROW_GREEN,
            arrow_direction::UP
        ));
        assert!(!has_block_desired_arrow(
            crate::renderer::traffic::arrows::BLOCK_ARROW_UP,
            ARROW_RED,
            arrow_direction::UP
        ));
    }
}
