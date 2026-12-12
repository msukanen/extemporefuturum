//! Map generation: locations of basic shapes joined by corridors.
//!
//! This module is plain Rust with no Godot types, so it can be tested without
//! the engine. A seed and [MapParams] always produce the same [Map].

mod chasm;
mod collapse;
mod corridor;
mod grid;
mod prop;
mod river;
mod secret;
mod shape;
mod stairs;
mod trim;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub use chasm::{ChasmParams, MAX_CHASM_WIDTH, PLANKS_PER_TILE};
pub use collapse::{CollapseParams, DEFAULT_WARNING_MS, MAX_COLLAPSE_DEPTH, Threat};
pub use prop::{MAX_PROPS, Prop, PropKind, PropParams};
pub use river::{
    Cover, DEFAULT_FLOOD_WARNING_MS, MAX_RIVER_WIDTH, MAX_WET_MARGIN, RiverParams, RiverThreat,
};
pub use secret::{MAX_SECRETS, Secret, SecretParams};
pub use shape::Shape;

use crate::rng::{Rng, mix};
use corridor::{StepCost, detours, erase_loops, route};
use grid::Grid;
use stairs::Stairs;
pub use stairs::{StairParams, Way};
use trim::trim;

/// Most locations a single map can hold.
pub const MAX_LOCATIONS: u32 = 64;

/// Free tiles kept between the bounding boxes of two locations.
const LOCATION_GAP: i32 = 4;
/// How close a corridor may pass to an unrelated location before it costs extra.
const KEEP_CLEAR: i32 = 2;
/// How far corridors may stray outside the outermost locations.
const ROUTE_MARGIN: i32 = 10;
/// Highest meaningful [MapParams::twist_noise].
pub const MAX_TWIST_NOISE: u32 = 160;
/// Twist noise above which corridors start taking detours.
pub const DETOUR_THRESHOLD: u32 = 100;
/// Gives the river its own random stream, so that it leaves the base map alone.
const RIVER_STREAM: u64 = 0x5249_5645_5200_0001;
/// Likewise for collapses.
const COLLAPSE_STREAM: u64 = 0x5255_4242_4c45_0001;
/// And for chasms.
const CHASM_STREAM: u64 = 0x4348_4153_4d00_0001;
/// And for secret rooms.
const SECRET_STREAM: u64 = 0x5345_4352_4554_0001;
/// And for props.
const PROP_STREAM: u64 = 0x5052_4f50_5300_0001;

/// A grid position. In the 3D view `y` runs along the Z axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TilePos {
    pub x: i32,
    pub y: i32,
}

impl TilePos {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    pub const fn offset(self, dx: i32, dy: i32) -> Self {
        Self::new(self.x + dx, self.y + dy)
    }
}

/// A floor tile of the base map. Anywhere without one is solid or empty, unless
/// a river has cut through it (see [Cover]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Tile {
    Room,
    Corridor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Location {
    pub shape: Shape,
    pub center: TilePos,
}

impl Location {
    /// All floor tiles of this location.
    pub fn cells(&self) -> impl Iterator<Item = TilePos> {
        let Self { shape, center } = *self;
        let (half_w, half_h) = shape.half_extent();
        (-half_h..=half_h).flat_map(move |dy| {
            (-half_w..=half_w)
                .filter(move |&dx| shape.contains(dx, dy))
                .map(move |dx| center.offset(dx, dy))
        })
    }

    /// The floor tile corridors lead to.
    pub fn anchor(&self) -> TilePos {
        let offset = self.shape.anchor();
        self.center.offset(offset.x, offset.y)
    }

    fn crowds(&self, other: &Self) -> bool {
        let (w, h) = self.shape.half_extent();
        let (other_w, other_h) = other.shape.half_extent();
        self.center.x.abs_diff(other.center.x) as i32 <= w + other_w + LOCATION_GAP
            && self.center.y.abs_diff(other.center.y) as i32 <= h + other_h + LOCATION_GAP
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CorridorStyle {
    Straight,
    Twisting,
}

/// A corridor between two locations, given as indices into [Map::locations].
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Link {
    pub from: usize,
    pub to: usize,
    pub style: CorridorStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapParams {
    /// Number of locations, clamped to `1..=MAX_LOCATIONS`.
    pub locations: u32,
    /// Chance, out of 100, for each corridor to twist.
    pub twisting_percent: u32,
    /// How hard twisting corridors wander, from 0 (hardly at all) to
    /// [MAX_TWIST_NOISE]; above [DETOUR_THRESHOLD] they also take detours.
    /// Changing it leaves locations and links as they were.
    pub twist_noise: u32,
    /// Corridors added beyond those needed to connect everything.
    pub extra_loops: u32,
    /// Corridor width in tiles, at least 1.
    pub corridor_width: i32,
    /// Chance, out of 100, for each spot where corridors come out too wide to
    /// be left as a wider pocket instead of trimmed. Such spots arise where
    /// routes double up, mostly at high [MapParams::twist_noise]; this does not
    /// create new ones.
    pub pocket_percent: u32,
    /// The underground river, absent by default.
    pub river: RiverParams,
    /// A chasm across the map, absent by default.
    pub chasm: ChasmParams,
    /// Large things standing in locations, none by default.
    pub props: PropParams,
    /// Rubble blocking parts of the map, none by default.
    pub collapses: CollapseParams,
    /// Rooms hidden behind the walls, none by default.
    pub secrets: SecretParams,
    /// The ways to other levels to build.
    pub stairs: StairParams,
}

/// What came about during a [Map::tick].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Happenings {
    /// Tiles on which rocks just fell.
    pub rocks: Vec<TilePos>,
    /// Tiles that just went under water.
    pub water: Vec<TilePos>,
}

impl Happenings {
    pub fn is_empty(&self) -> bool {
        self.rocks.is_empty() && self.water.is_empty()
    }
}

/// What a bout of digging did to a tile of rubble.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dig {
    /// The tile is open now.
    Cleared,
    /// Rubble remains, needing this much more effort.
    Remaining(u32),
}

impl Default for MapParams {
    fn default() -> Self {
        Self {
            locations: 8,
            twisting_percent: 50,
            twist_noise: 30,
            extra_loops: 2,
            corridor_width: 2,
            pocket_percent: 0,
            river: RiverParams::default(),
            chasm: ChasmParams::default(),
            props: PropParams::default(),
            collapses: CollapseParams::default(),
            secrets: SecretParams::default(),
            stairs: StairParams::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Map {
    locations: Vec<Location>,
    links: Vec<Link>,
    tiles: BTreeMap<TilePos, Tile>,
    covers: BTreeMap<TilePos, Cover>,
    props: Vec<Prop>,
    /// The tiles the props stand on.
    prop_tiles: BTreeSet<TilePos>,
    /// Effort still needed to clear each tile of rubble.
    rubble: BTreeMap<TilePos, u32>,
    /// Collapses that have given warning and are yet to fall.
    threats: Vec<Threat>,
    /// Rivers that have given warning and are yet to break in.
    river_threats: Vec<RiverThreat>,
    corridor_width: i32,
    /// Planks laid so far on chasm tiles not yet bridged.
    #[serde(default)]
    planks: BTreeMap<TilePos, u32>,
    /// Rooms behind the walls, hidden and found.
    #[serde(default)]
    secrets: Vec<Secret>,
    /// The ways to the levels above and below.
    #[serde(default)]
    stairs: Stairs,
}

impl Map {
    pub fn generate(seed: u64, params: &MapParams) -> Self {
        let mut rng = Rng::new(seed);
        let count = params.locations.clamp(1, MAX_LOCATIONS) as usize;
        let locations = place_locations(&mut rng, count);
        let links = plan_links(&mut rng, &locations, params);
        let tiles = carve(seed, &locations, &links, params);
        let mut map = Self {
            locations,
            links,
            tiles,
            covers: BTreeMap::new(),
            props: Vec::new(),
            prop_tiles: BTreeSet::new(),
            rubble: BTreeMap::new(),
            threats: Vec::new(),
            river_threats: Vec::new(),
            corridor_width: params.corridor_width.max(1),
            planks: BTreeMap::new(),
            secrets: Vec::new(),
            stairs: Stairs::default(),
        };

        // Layers go on in this order: a chasm opens over any water, props
        // keep out of both, and collapses respect all of them.
        let river_seed = mix(seed ^ RIVER_STREAM);
        if Rng::new(river_seed).chance(params.river.chance_percent) {
            map.add_river(mix(river_seed), &params.river);
        }
        let chasm_seed = mix(seed ^ CHASM_STREAM);
        if Rng::new(chasm_seed).chance(params.chasm.chance_percent) {
            map.add_chasm(mix(chasm_seed), &params.chasm);
        }
        map.add_stairs(&params.stairs);
        map.add_props(mix(seed ^ PROP_STREAM), &params.props);
        map.add_collapses(mix(seed ^ COLLAPSE_STREAM), &params.collapses);
        secret::hide(&mut map, mix(seed ^ SECRET_STREAM), &params.secrets);
        map
    }

    /// Every secret room, hidden or found.
    pub fn secrets(&self) -> &[Secret] {
        &self.secrets
    }

    /// The hidden secret room whose door is at `pos`, if there is one.
    pub fn secret_behind(&self, pos: TilePos) -> Option<usize> {
        self.secrets.iter().position(|secret| !secret.is_found() && secret.door().contains(&pos))
    }

    /// Opens up secret room number `index`. Returns whether it was hidden.
    pub fn open_secret(&mut self, index: usize) -> bool {
        secret::open(self, index)
    }

    /// Builds the stairs asked for that the map does not have yet.
    pub fn add_stairs(&mut self, params: &StairParams) {
        stairs::build(self, params);
    }

    /// Where the way to the level above is, if there is one.
    pub fn stairs_up(&self) -> Option<TilePos> {
        self.stairs.up
    }

    /// Where the way to the level below is, if there is one.
    pub fn stairs_down(&self) -> Option<TilePos> {
        self.stairs.down
    }

    /// Which way the stairs at `pos` lead, if there are any there.
    pub fn stair_at(&self, pos: TilePos) -> Option<Way> {
        if self.stairs.up == Some(pos) {
            Some(Way::Up)
        } else {
            (self.stairs.down == Some(pos)).then_some(Way::Down)
        }
    }

    /// Stands up to `params.count` more props on location floors and returns how
    /// many found a spot. Meant for setting a map up.
    pub fn add_props(&mut self, seed: u64, params: &PropParams) -> u32 {
        prop::furnish(self, seed, params)
    }

    /// Every prop, in the order they were placed.
    pub fn props(&self) -> &[Prop] {
        &self.props
    }

    /// Whether a prop stands on `pos`.
    pub fn has_prop(&self, pos: TilePos) -> bool {
        self.prop_tiles.contains(&pos)
    }

    /// Brings down up to `params.count` collapses at once, without warning, and
    /// returns how many found a spot. Meant for setting a map up; for a map in
    /// play use [Map::threaten_collapse].
    pub fn add_collapses(&mut self, seed: u64, params: &CollapseParams) -> u32 {
        collapse::collapse(self, seed, params)
    }

    /// Puts one collapse on notice: nothing falls until [Map::tick] has used up
    /// `warning_ms`, which leaves time to clear the danger zone. A sprung trap
    /// passes zero and falls on the very next tick.
    ///
    /// `near` aims it within a radius of a position. `params.count` is ignored.
    /// Returns `None` if no spot fits the rules.
    pub fn threaten_collapse(
        &mut self,
        seed: u64,
        params: &CollapseParams,
        near: Option<(TilePos, i32)>,
        warning_ms: u32,
    ) -> Option<&Threat> {
        collapse::threaten(self, seed, params, near, warning_ms)
            .then(|| self.threats.last())
            .flatten()
    }

    /// Collapses that have given warning and are yet to fall.
    pub fn threats(&self) -> &[Threat] {
        &self.threats
    }

    /// Lets `elapsed_ms` pass and reports what came about: whatever stands on
    /// one of the listed tiles has been caught.
    pub fn tick(&mut self, elapsed_ms: u32) -> Happenings {
        let mut due = Vec::new();
        self.river_threats.retain_mut(|threat| {
            threat.remaining_ms = threat.remaining_ms.saturating_sub(elapsed_ms);
            let waiting = threat.remaining_ms > 0;
            if !waiting {
                due.push(threat.clone());
            }
            waiting
        });
        // Water first: rocks falling at the same moment must not land in it.
        let mut water = Vec::new();
        for river in due {
            let new = river.tiles.iter().filter(|&&pos| !self.is_water(pos));
            water.extend(new.copied().collect::<Vec<_>>());
            self.add_river(river.seed, &river.params);
        }
        Happenings { rocks: collapse::tick(self, elapsed_ms), water }
    }

    /// Digs at the rubble on `pos`. How much `effort` one bout amounts to is up
    /// to the digger's skill and tools. Returns `None` if there is no rubble.
    pub fn dig(&mut self, pos: TilePos, effort: u32) -> Option<Dig> {
        let left = self.rubble.get_mut(&pos)?;
        *left = left.saturating_sub(effort);
        Some(if *left == 0 {
            self.rubble.remove(&pos);
            Dig::Cleared
        } else {
            Dig::Remaining(*left)
        })
    }

    /// The effort still needed to clear the rubble at `pos`, if there is any.
    pub fn rubble(&self, pos: TilePos) -> Option<u32> {
        self.rubble.get(&pos).copied()
    }

    /// Every tile of rubble with the effort it still needs, in a stable order.
    pub fn rubble_tiles(&self) -> impl Iterator<Item = (TilePos, u32)> {
        self.rubble.iter().map(|(&pos, &effort)| (pos, effort))
    }

    /// The way in: where reachability is judged from.
    pub fn entrance(&self) -> TilePos {
        self.locations[0].anchor()
    }

    /// Everything that can be walked or swum to from the entrance.
    pub fn reachable(&self) -> HashSet<TilePos> {
        self.passable_grid().fill([self.entrance()]).positions().collect()
    }

    /// For each location, whether something as wide as the corridors can get to
    /// it from the entrance.
    pub fn reachable_locations(&self) -> Vec<bool> {
        self.locations_reached_in(&self.passable_grid())
    }

    fn passable_grid(&self) -> Grid {
        let mut grid = Grid::new(self.bounds());
        let water = self.covers.iter().filter(|(_, cover)| cover.is_water());
        for &pos in self.tiles.keys().chain(water.map(|(pos, _)| pos)) {
            grid.set(pos, !self.rubble.contains_key(&pos) && !self.has_prop(pos));
        }
        grid
    }

    fn locations_reached_in(&self, passable: &Grid) -> Vec<bool> {
        let width = self.corridor_width;
        // Positions are the lowest corner of such a body.
        let covering = |pos: TilePos| {
            (0..width).flat_map(move |dy| (0..width).map(move |dx| pos.offset(-dx, -dy)))
        };
        let seen = passable.eroded(width).fill(covering(self.entrance()));
        self.locations
            .iter()
            .map(|location| covering(location.anchor()).any(|pos| seen.contains(pos)))
            .collect()
    }

    /// Lets a river break in at once, without warning, whatever
    /// [RiverParams::chance_percent] says. Rivers add up. Meant for setting a
    /// map up; for a map in play use [Map::threaten_river].
    pub fn add_river(&mut self, seed: u64, params: &RiverParams) {
        let mut covers = std::mem::take(&mut self.covers);
        self.run_river(seed, params, &mut covers);
        self.covers = covers;
        // Rushing water carries rubble away, falling rocks included.
        let covers = &self.covers;
        let dry = |pos: &TilePos| !covers.get(pos).is_some_and(|cover| cover.is_water());
        self.rubble.retain(|pos, _| dry(pos));
        self.threats.retain_mut(|threat| threat.keep_tiles(dry));
    }

    fn run_river(&self, seed: u64, params: &RiverParams, covers: &mut BTreeMap<TilePos, Cover>) {
        let landmarks: Vec<TilePos> = self.locations.iter().map(Location::anchor).collect();
        let bounds = extent(self.tiles.keys().copied());
        river::flood(seed, params, &self.tiles, bounds, &landmarks, covers);
        for spot in [self.stairs.up, self.stairs.down].iter().flatten() {
            covers.remove(spot);
        }
    }

    fn is_water(&self, pos: TilePos) -> bool {
        self.cover(pos).is_some_and(Cover::is_water)
    }

    /// Opens a chasm at once, whatever [ChasmParams::chance_percent] says. Meant
    /// for setting a map up.
    pub fn add_chasm(&mut self, seed: u64, params: &ChasmParams) {
        let landmarks: Vec<TilePos> = self.locations.iter().map(Location::anchor).collect();
        let bounds = extent(self.tiles.keys().copied());
        let way_in = self.entrance();
        chasm::split(seed, params, &self.tiles, bounds, &landmarks, way_in, &mut self.covers);
        for spot in [self.stairs.up, self.stairs.down].iter().flatten() {
            self.covers.remove(spot);
        }
        let covers = &self.covers;
        self.rubble.retain(|pos, _| covers.get(pos) != Some(&Cover::Chasm));
    }

    /// Whether `pos` is a chasm not yet bridged.
    pub fn is_chasm(&self, pos: TilePos) -> bool {
        self.cover(pos) == Some(Cover::Chasm)
    }

    /// Whether any of the map is chasm not yet bridged.
    pub fn has_chasm(&self) -> bool {
        self.covers.values().any(|&cover| cover == Cover::Chasm)
    }

    /// Lays a plank on the chasm at `pos`, and returns how many more it takes
    /// to bridge it: none once it is a bridge. `None` if there is no chasm
    /// there.
    pub fn lay_plank(&mut self, pos: TilePos) -> Option<u32> {
        if !self.is_chasm(pos) {
            return None;
        }
        let laid = self.planks.entry(pos).or_insert(0);
        *laid += 1;
        let left = PLANKS_PER_TILE.saturating_sub(*laid);
        if left == 0 {
            self.planks.remove(&pos);
            self.covers.insert(pos, Cover::Bridge);
        }
        Some(left)
    }

    /// Planks laid on the chasm at `pos` so far, short of a bridge.
    pub fn planks_at(&self, pos: TilePos) -> u32 {
        self.planks.get(&pos).copied().unwrap_or(0)
    }

    /// Every tile that can be walked to from `start` as things stand, without
    /// crossing a chasm.
    pub fn walkable_from(&self, start: TilePos) -> HashSet<TilePos> {
        let mut seen = HashSet::new();
        if !self.is_passable(start) {
            return seen;
        }
        seen.insert(start);
        let mut queue = vec![start];
        while let Some(pos) = queue.pop() {
            for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
                let next = pos.offset(dx, dy);
                if self.is_passable(next) && seen.insert(next) {
                    queue.push(next);
                }
            }
        }
        seen
    }

    /// The dry floor nearest to `x`, `y` that can be walked to from the way in
    /// or across a chasm from it, for landing on after a fall.
    pub fn landing_near(&self, x: f32, y: f32) -> Option<TilePos> {
        let reachable = self.reachable();
        self.tiles
            .keys()
            .copied()
            .filter(|&pos| {
                reachable.contains(&pos)
                    && self.is_passable(pos)
                    && self.cover(pos).is_none()
                    && self.stair_at(pos).is_none()
            })
            .min_by(|a, b| {
                let away = |p: &TilePos| (p.x as f32 - x).hypot(p.y as f32 - y);
                away(a).total_cmp(&away(b)).then(a.cmp(b))
            })
    }

    /// Puts a river on notice: no water arrives until [Map::tick] has used up
    /// `warning_ms`. It then runs just as [Map::add_river] would with the same
    /// seed. Returns `None` if it would flood nothing new.
    pub fn threaten_river(
        &mut self,
        seed: u64,
        params: &RiverParams,
        warning_ms: u32,
    ) -> Option<&RiverThreat> {
        // Rehearse the river on its own to learn where it goes.
        let mut course = BTreeMap::new();
        self.run_river(seed, params, &mut course);
        let tiles: Vec<TilePos> = course
            .into_iter()
            .filter(|&(pos, cover)| cover.is_water() && !self.is_water(pos))
            .map(|(pos, _)| pos)
            .collect();
        if tiles.is_empty() {
            return None;
        }
        self.river_threats.push(RiverThreat {
            seed,
            params: *params,
            tiles,
            warning_ms,
            remaining_ms: warning_ms,
        });
        self.river_threats.last()
    }

    /// Rivers that have given warning and are yet to break in.
    pub fn river_threats(&self) -> &[RiverThreat] {
        &self.river_threats
    }

    pub fn locations(&self) -> &[Location] {
        &self.locations
    }

    pub fn links(&self) -> &[Link] {
        &self.links
    }

    /// Every base map floor tile, in a stable order.
    pub fn tiles(&self) -> impl Iterator<Item = (TilePos, Tile)> {
        self.tiles.iter().map(|(&pos, &tile)| (pos, tile))
    }

    /// The base map floor at `pos`, whatever may be covering it.
    pub fn tile(&self, pos: TilePos) -> Option<Tile> {
        self.tiles.get(&pos).copied()
    }

    /// Everything lying over the map, in a stable order.
    pub fn covers(&self) -> impl Iterator<Item = (TilePos, Cover)> {
        self.covers.iter().map(|(&pos, &cover)| (pos, cover))
    }

    pub fn cover(&self, pos: TilePos) -> Option<Cover> {
        self.covers.get(&pos).copied()
    }

    /// Whether `pos` can be walked, waded or swum right now: base floor or
    /// water, with no rubble or prop on it.
    pub fn is_passable(&self, pos: TilePos) -> bool {
        self.is_hollow(pos)
            && !self.rubble.contains_key(&pos)
            && !self.has_prop(pos)
            && !self.is_chasm(pos)
    }

    /// Whether `pos` is anything other than solid rock or the void.
    fn is_hollow(&self, pos: TilePos) -> bool {
        self.tiles.contains_key(&pos) || self.cover(pos).is_some_and(Cover::is_water)
    }

    /// Solid tiles touching floor or water, diagonals included. Rubble does not
    /// count as wall.
    pub fn walls(&self) -> BTreeSet<TilePos> {
        // Wet tiles are all base floor, so these two cover everything passable.
        self.tiles
            .keys()
            .chain(self.covers.keys())
            .flat_map(|&pos| neighbourhood(pos, 1))
            .filter(|&pos| !self.is_hollow(pos))
            .collect()
    }

    /// Smallest and largest coordinates holding floor, water or wall.
    pub fn bounds(&self) -> (TilePos, TilePos) {
        let (min, max) = extent(self.tiles.keys().chain(self.covers.keys()).copied());
        (min.offset(-1, -1), max.offset(1, 1))
    }

    /// Text rendering: `.` location floor, `=` corridor, `#` wall, `~` deep
    /// water, `-` shallow water, `,` wet floor, `%` rubble, `O` prop.
    pub fn to_ascii(&self) -> String {
        let walls = self.walls();
        let (min, max) = self.bounds();
        let mut text = String::new();
        for y in min.y..=max.y {
            for x in min.x..=max.x {
                let pos = TilePos::new(x, y);
                if self.rubble.contains_key(&pos) {
                    text.push('%');
                    continue;
                }
                if self.has_prop(pos) {
                    text.push('O');
                    continue;
                }
                text.push(match (self.cover(pos), self.tile(pos)) {
                    (Some(Cover::Deep), _) => '~',
                    (Some(Cover::Shallow), _) => '-',
                    (Some(Cover::Wet), _) => ',',
                    (Some(Cover::Chasm), _) => 'v',
                    (Some(Cover::Bridge), _) => '+',
                    (None, Some(Tile::Room)) => '.',
                    (None, Some(Tile::Corridor)) => '=',
                    (None, None) if walls.contains(&pos) => '#',
                    (None, None) => ' ',
                });
            }
            text.push('\n');
        }
        text
    }
}

/// What can be reached from the entrance at some moment.
struct Reach {
    tiles: Grid,
    locations: Vec<bool>,
}

impl Reach {
    fn of(map: &Map) -> Self {
        let passable = map.passable_grid();
        Self {
            locations: map.locations_reached_in(&passable),
            tiles: passable.fill([map.entrance()]),
        }
    }

    /// Whether, now that `blocked` has been put in the way, everything else is
    /// still reachable. If so, this is brought up to date.
    fn survives(&mut self, map: &Map, blocked: &[TilePos]) -> bool {
        // Blocking only ever shrinks what is reachable, so counting is enough:
        // all that may disappear are the blocked tiles themselves.
        let lost = blocked.iter().filter(|&&pos| self.tiles.contains(pos)).count();
        let passable = map.passable_grid();
        let reached = passable.fill([map.entrance()]);
        let kept = reached.len() + lost == self.tiles.len()
            && map.locations_reached_in(&passable) == self.locations;
        if kept {
            self.tiles = reached;
        }
        kept
    }
}

/// The square of tiles within `radius` of `pos`, itself included.
fn neighbourhood(pos: TilePos, radius: i32) -> impl Iterator<Item = TilePos> {
    (-radius..=radius)
        .flat_map(move |dy| (-radius..=radius).map(move |dx| pos.offset(dx, dy)))
}

fn extent(positions: impl Iterator<Item = TilePos>) -> (TilePos, TilePos) {
    positions
        .fold(None, |found: Option<(TilePos, TilePos)>, p| {
            let (min, max) = found.unwrap_or((p, p));
            Some((
                TilePos::new(min.x.min(p.x), min.y.min(p.y)),
                TilePos::new(max.x.max(p.x), max.y.max(p.y)),
            ))
        })
        .unwrap_or((TilePos::new(0, 0), TilePos::new(0, 0)))
}

/// Scatters locations so that none crowds another, widening the area whenever
/// room runs out.
fn place_locations(rng: &mut Rng, count: usize) -> Vec<Location> {
    let mut reach = 9 * (count as f64).sqrt().ceil() as i32;
    let mut placed: Vec<Location> = Vec::with_capacity(count);
    let mut failures = 0;
    while placed.len() < count {
        let candidate = Location {
            shape: Shape::random(rng),
            center: TilePos::new(rng.range(-reach, reach), rng.range(-reach, reach)),
        };
        if placed.iter().any(|other| candidate.crowds(other)) {
            failures += 1;
            if failures >= 50 {
                reach += 4;
                failures = 0;
            }
        } else {
            placed.push(candidate);
            failures = 0;
        }
    }
    placed
}

fn distance_squared(a: &Location, b: &Location) -> i64 {
    let dx = i64::from(a.center.x - b.center.x);
    let dy = i64::from(a.center.y - b.center.y);
    dx * dx + dy * dy
}

/// A minimum spanning tree, which connects everything, plus a few short extra
/// links to form loops.
fn plan_links(rng: &mut Rng, locations: &[Location], params: &MapParams) -> Vec<Link> {
    let count = locations.len();
    let mut pairs = Vec::new();
    let mut connected = vec![false; count];
    connected[0] = true;
    for _ in 1..count {
        let nearest = (0..count)
            .filter(|&a| connected[a])
            .flat_map(|a| (0..count).map(move |b| (a, b)))
            .filter(|&(_, b)| !connected[b])
            .min_by_key(|&(a, b)| (distance_squared(&locations[a], &locations[b]), a, b));
        if let Some((a, b)) = nearest {
            connected[b] = true;
            pairs.push((a.min(b), a.max(b)));
        }
    }

    let mut spare: Vec<(usize, usize)> = (0..count)
        .flat_map(|a| (a + 1..count).map(move |b| (a, b)))
        .filter(|pair| !pairs.contains(pair))
        .collect();
    spare.sort_by_key(|&(a, b)| (distance_squared(&locations[a], &locations[b]), a, b));
    let mut loops = 0;
    for pair in spare {
        if loops == params.extra_loops {
            break;
        }
        if rng.chance(50) {
            pairs.push(pair);
            loops += 1;
        }
    }

    pairs
        .into_iter()
        .map(|(from, to)| {
            let style = if rng.chance(params.twisting_percent) {
                CorridorStyle::Twisting
            } else {
                CorridorStyle::Straight
            };
            Link { from, to, style }
        })
        .collect()
}

/// Lays down location floors, then routes and carves each corridor.
fn carve(
    seed: u64,
    locations: &[Location],
    links: &[Link],
    params: &MapParams,
) -> BTreeMap<TilePos, Tile> {
    let width = params.corridor_width.max(1);
    let twist_noise = params.twist_noise.min(MAX_TWIST_NOISE);
    // Twisting corridors turn more freely the noisier they are.
    let twist_turn = 30u32.saturating_sub(2 * twist_noise).max(2);
    // Beyond 100 the noise would start to drown out the penalties that keep
    // corridors clear of other things, so those grow along with it. Noise alone
    // stops adding much there too, so twisting corridors also take detours.
    let excess = twist_noise.saturating_sub(DETOUR_THRESHOLD);
    let extra_penalty = 6 * excess;
    let detour_reach = (excess / 5) as i32;

    let mut tiles = BTreeMap::new();
    // Routes already taken, and the tiles close enough to them that a second
    // corridor there would merge into a wider one.
    let mut routes: HashSet<TilePos> = HashSet::new();
    let mut beside: HashSet<TilePos> = HashSet::new();
    // Which location owns a tile, and which ones (as a bit set) are near it.
    let mut owner: HashMap<TilePos, usize> = HashMap::new();
    let mut near: HashMap<TilePos, u64> = HashMap::new();
    for (index, location) in locations.iter().enumerate() {
        for cell in location.cells() {
            tiles.insert(cell, Tile::Room);
            owner.insert(cell, index);
            for close in neighbourhood(cell, KEEP_CLEAR + width - 1) {
                *near.entry(close).or_default() |= 1 << index;
            }
        }
    }

    let (min, max) = extent(owner.keys().copied());
    let bounds = (
        min.offset(-ROUTE_MARGIN, -ROUTE_MARGIN),
        max.offset(ROUTE_MARGIN, ROUTE_MARGIN),
    );

    for (number, link) in links.iter().enumerate() {
        let noise_seed = mix(seed ^ mix(number as u64 + 1));
        let ends: u64 = (1 << link.from) | (1 << link.to);
        let start = locations[link.from].anchor();
        let goal = locations[link.to].anchor();

        let mut stops = match link.style {
            CorridorStyle::Straight => Vec::new(),
            CorridorStyle::Twisting => detours(
                &mut Rng::new(mix(noise_seed)),
                start,
                goal,
                detour_reach,
                |p| {
                    let (min, max) = bounds;
                    (min.x..=max.x).contains(&p.x)
                        && (min.y..=max.y).contains(&p.y)
                        && !near.contains_key(&p)
                        && !beside.contains(&p)
                },
            ),
        };
        stops.push(goal);

        let mut path = vec![start];
        let mut from = start;
        for stop in stops {
            // Keeps this leg from running alongside the corridor's earlier
            // ones, other than where it carries on from them.
            let trodden: HashSet<TilePos> = path
                .iter()
                .filter(|p| p.x.abs_diff(from.x).max(p.y.abs_diff(from.y)) > width as u32)
                .flat_map(|&p| neighbourhood(p, width))
                .collect();
            // Capped: runs longer than the route margin could leave no path.
            let min_run = width.min(4) as u8;
            let leg = route(from, stop, bounds, 8, min_run, |pos| {
                if owner.get(&pos).is_some_and(|&o| o == link.from || o == link.to) {
                    return StepCost { step: 10, turn: 0 };
                }
                let intrusion = if near.get(&pos).is_some_and(|&mask| mask & !ends != 0) {
                    80 + extra_penalty
                } else {
                    0
                };
                // Following an existing route exactly is slightly cheaper;
                // running alongside one is discouraged.
                let base = if trodden.contains(&pos) {
                    150 + extra_penalty
                } else if routes.contains(&pos) {
                    8
                } else if beside.contains(&pos) {
                    50 + extra_penalty
                } else {
                    10
                };
                match link.style {
                    CorridorStyle::Straight => StepCost { step: base + intrusion, turn: 30 },
                    CorridorStyle::Twisting => StepCost {
                        step: base + intrusion + noise(noise_seed, pos, 2 * twist_noise),
                        turn: twist_turn,
                    },
                }
            });
            path.extend(leg.into_iter().skip(1));
            from = stop;
        }

        for step in erase_loops(&path) {
            routes.insert(step);
            beside.extend(neighbourhood(step, width));
            for dy in 0..width {
                for dx in 0..width {
                    tiles.entry(step.offset(dx, dy)).or_insert(Tile::Corridor);
                }
            }
        }
    }
    trim(&mut tiles, width, seed, params.pocket_percent);
    tiles
}

/// Uneven ground for twisting corridors: one random cost below `amplitude` per
/// 3x3 patch. A different amplitude scales the same pattern.
fn noise(seed: u64, pos: TilePos, amplitude: u32) -> u32 {
    let patch_x = pos.x.div_euclid(3) as u32;
    let patch_y = pos.y.div_euclid(3) as u32;
    let key = (u64::from(patch_x) << 32) | u64::from(patch_y);
    let fraction = (mix(seed ^ mix(key)) % 1024) as u32;
    fraction * amplitude / 1024
}

// In a save a position is written "x,y", which also lets it be the key of a
// JSON object.
impl serde::Serialize for TilePos {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&format_args!("{},{}", self.x, self.y))
    }
}

impl<'de> serde::Deserialize<'de> for TilePos {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = <std::borrow::Cow<'de, str>>::deserialize(deserializer)?;
        let parsed = text
            .split_once(',')
            .and_then(|(x, y)| Some(Self::new(x.trim().parse().ok()?, y.trim().parse().ok()?)));
        parsed.ok_or_else(|| serde::de::Error::custom(format!("not a tile position: {text:?}")))
    }
}
