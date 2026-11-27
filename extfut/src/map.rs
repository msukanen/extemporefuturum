//! Map generation: locations of basic shapes joined by corridors.
//!
//! This module is plain Rust with no Godot types, so it can be tested without
//! the engine. A seed and [MapParams] always produce the same [Map].

mod corridor;
mod river;
mod shape;
mod trim;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub use river::{Cover, MAX_RIVER_WIDTH, MAX_WET_MARGIN, RiverParams};
pub use shape::Shape;

use crate::rng::{Rng, mix};
use corridor::{StepCost, detours, erase_loops, route};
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tile {
    Room,
    Corridor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorridorStyle {
    Straight,
    Twisting,
}

/// A corridor between two locations, given as indices into [Map::locations].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Map {
    locations: Vec<Location>,
    links: Vec<Link>,
    tiles: BTreeMap<TilePos, Tile>,
    covers: BTreeMap<TilePos, Cover>,
}

impl Map {
    pub fn generate(seed: u64, params: &MapParams) -> Self {
        let mut rng = Rng::new(seed);
        let count = params.locations.clamp(1, MAX_LOCATIONS) as usize;
        let locations = place_locations(&mut rng, count);
        let links = plan_links(&mut rng, &locations, params);
        let tiles = carve(seed, &locations, &links, params);
        let mut map = Self { locations, links, tiles, covers: BTreeMap::new() };

        let river_seed = mix(seed ^ RIVER_STREAM);
        if Rng::new(river_seed).chance(params.river.chance_percent) {
            map.add_river(mix(river_seed), &params.river);
        }
        map
    }

    /// Lets a river break in, whatever [RiverParams::chance_percent] says. This
    /// works on a map already in play, and rivers add up.
    pub fn add_river(&mut self, seed: u64, params: &RiverParams) {
        let landmarks: Vec<TilePos> = self.locations.iter().map(Location::anchor).collect();
        let bounds = extent(self.tiles.keys().copied());
        river::flood(seed, params, &self.tiles, bounds, &landmarks, &mut self.covers);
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

    /// Whether `pos` can be walked, waded or swum: base floor or water.
    pub fn is_passable(&self, pos: TilePos) -> bool {
        self.tiles.contains_key(&pos) || self.cover(pos).is_some_and(Cover::is_water)
    }

    /// Impassable tiles touching passable ones, diagonals included.
    pub fn walls(&self) -> BTreeSet<TilePos> {
        // Wet tiles are all base floor, so these two cover everything passable.
        self.tiles
            .keys()
            .chain(self.covers.keys())
            .flat_map(|&pos| neighbourhood(pos, 1))
            .filter(|&pos| !self.is_passable(pos))
            .collect()
    }

    /// Smallest and largest coordinates holding floor, water or wall.
    pub fn bounds(&self) -> (TilePos, TilePos) {
        let (min, max) = extent(self.tiles.keys().chain(self.covers.keys()).copied());
        (min.offset(-1, -1), max.offset(1, 1))
    }

    /// Text rendering: `.` location floor, `=` corridor, `#` wall, `~` deep
    /// water, `-` shallow water, `,` wet floor.
    pub fn to_ascii(&self) -> String {
        let walls = self.walls();
        let (min, max) = self.bounds();
        let mut text = String::new();
        for y in min.y..=max.y {
            for x in min.x..=max.x {
                let pos = TilePos::new(x, y);
                text.push(match (self.cover(pos), self.tile(pos)) {
                    (Some(Cover::Deep), _) => '~',
                    (Some(Cover::Shallow), _) => '-',
                    (Some(Cover::Wet), _) => ',',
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
