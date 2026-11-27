//! Collapses: rubble that blocks parts of the map until it is dug away.
//!
//! The first location counts as the way in. Unless
//! [CollapseParams::may_cut_off] is set, a collapse is only placed where
//! everything that could be reached from there can still be reached without
//! digging.

use std::collections::HashSet;

use super::grid::Grid;
use super::{Map, Tile, TilePos, neighbourhood};
use crate::rng::Rng;

/// Longest stretch of corridor [CollapseParams::depth] can fill.
pub const MAX_COLLAPSE_DEPTH: i32 = 6;
/// A fair warning before a collapse, in milliseconds.
pub const DEFAULT_WARNING_MS: u32 = 3000;

/// Tries per requested collapse before giving up on finding a spot.
const ATTEMPTS: u32 = 60;
/// Tiles kept free between two collapses.
const SPACING: i32 = 2;
/// Out of 100 attempts, how many aim at a corridor rather than a location.
const CORRIDOR_SHARE: u32 = 70;
const SIDES: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CollapseParams {
    /// Collapses to place. Fewer appear if there is nowhere suitable, which is
    /// common unless `may_cut_off` is set.
    pub count: u32,
    /// How many tiles of corridor each one fills, clamped to
    /// `1..=MAX_COLLAPSE_DEPTH`.
    pub depth: i32,
    /// Digging effort needed to clear one tile, at least 1.
    pub effort: u32,
    /// Allows collapses that cut places off until dug through. Set this only
    /// where the player is sure to have the means to dig.
    pub may_cut_off: bool,
}

impl Default for CollapseParams {
    fn default() -> Self {
        Self { count: 0, depth: 2, effort: 3, may_cut_off: false }
    }
}

/// A collapse that has given warning but not yet come down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Threat {
    tiles: Vec<TilePos>,
    warning_ms: u32,
    remaining_ms: u32,
    effort: u32,
}

impl Threat {
    /// The danger zone: where the rubble is going to land.
    pub fn tiles(&self) -> &[TilePos] {
        &self.tiles
    }

    /// How long the warning was to begin with, in milliseconds.
    pub fn warning_ms(&self) -> u32 {
        self.warning_ms
    }

    /// Time left before the rocks fall, in milliseconds.
    pub fn remaining_ms(&self) -> u32 {
        self.remaining_ms
    }

    /// Narrows the danger zone to the tiles that pass `keep`; false once none
    /// are left.
    pub(super) fn keep_tiles(&mut self, keep: impl Fn(&TilePos) -> bool) -> bool {
        self.tiles.retain(|pos| keep(pos));
        !self.tiles.is_empty()
    }
}

/// Places up to `params.count` collapses on the map and returns how many fit.
pub(super) fn collapse(map: &mut Map, seed: u64, params: &CollapseParams) -> u32 {
    holding_threats(map, |map| {
        place(map, seed, params, params.count, None).len() as u32
    })
}

/// Picks a spot for one collapse and puts it on notice. False if no spot fits.
pub(super) fn threaten(
    map: &mut Map,
    seed: u64,
    params: &CollapseParams,
    near: Option<(TilePos, i32)>,
    warning_ms: u32,
) -> bool {
    let spot = holding_threats(map, |map| {
        let spot = place(map, seed, params, 1, near).pop()?;
        for pos in &spot {
            map.rubble.remove(pos); // only chosen for now
        }
        Some(spot)
    });
    let Some(tiles) = spot else {
        return false;
    };
    map.threats.push(Threat {
        tiles,
        warning_ms,
        remaining_ms: warning_ms,
        effort: params.effort.max(1),
    });
    true
}

/// Lets time pass, brings down every collapse whose warning has run out and
/// returns the tiles that were buried.
pub(super) fn tick(map: &mut Map, elapsed_ms: u32) -> Vec<TilePos> {
    let mut fallen = Vec::new();
    let rubble = &mut map.rubble;
    map.threats.retain_mut(|threat| {
        threat.remaining_ms = threat.remaining_ms.saturating_sub(elapsed_ms);
        let waiting = threat.remaining_ms > 0;
        if !waiting {
            for &pos in &threat.tiles {
                rubble.insert(pos, threat.effort);
                fallen.push(pos);
            }
        }
        waiting
    });
    fallen
}

/// Runs `action` as though every pending collapse had already come down, so that
/// whatever it places is judged together with them.
fn holding_threats<T>(map: &mut Map, action: impl FnOnce(&mut Map) -> T) -> T {
    let held: Vec<TilePos> = map
        .threats
        .iter()
        .flat_map(|threat| threat.tiles.iter().copied())
        .filter(|pos| !map.rubble.contains_key(pos))
        .collect();
    for &pos in &held {
        map.rubble.insert(pos, 1);
    }
    let result = action(map);
    for pos in &held {
        map.rubble.remove(pos);
    }
    result
}

/// Buries up to `count` spots, aimed within `near`'s radius of its position if
/// given, and returns the tiles of each.
fn place(
    map: &mut Map,
    seed: u64,
    params: &CollapseParams,
    count: u32,
    near: Option<(TilePos, i32)>,
) -> Vec<Vec<TilePos>> {
    let mut rng = Rng::new(seed);
    let in_range = |pos: TilePos| {
        near.is_none_or(|(centre, radius)| {
            let distance = pos.x.abs_diff(centre.x).max(pos.y.abs_diff(centre.y));
            i64::from(distance) <= i64::from(radius)
        })
    };
    let of_kind = |kind: Tile| -> Vec<TilePos> {
        map.tiles
            .iter()
            .filter(|&(&p, &t)| t == kind && in_range(p))
            .map(|(&p, _)| p)
            .collect()
    };
    let corridors = of_kind(Tile::Corridor);
    let rooms = of_kind(Tile::Room);
    // Never buried: where corridors lead, and the whole way in.
    let spared: HashSet<TilePos> = map
        .locations
        .iter()
        .map(|location| location.anchor())
        .chain(map.locations.first().into_iter().flat_map(|first| first.cells()))
        .collect();

    // What could be reached so far; only needed when nothing may be cut off.
    let mut baseline = (!params.may_cut_off && count > 0).then(|| Reach::of(map));
    let mut placed = Vec::new();
    // Once a kind of spot has run dry, it is not searched again.
    let mut dry = [corridors.is_empty(), rooms.is_empty()];
    while placed.len() < count as usize && dry.contains(&false) {
        let wanted = usize::from(!rng.chance(CORRIDOR_SHARE));
        // Falls back to the other kind if the wanted one has nowhere to go.
        let found = [wanted, 1 - wanted].into_iter().find_map(|kind| {
            if dry[kind] {
                return None;
            }
            for _ in 0..ATTEMPTS {
                let from = if kind == 0 { &corridors } else { &rooms };
                let at = from[rng.range(0, from.len() as i32 - 1) as usize];
                let spot = if kind == 0 {
                    let depth = params.depth.clamp(1, MAX_COLLAPSE_DEPTH);
                    corridor_slab(map, at, depth)
                } else {
                    Some(heap(map, &mut rng, at))
                };
                let Some(tiles) = spot else {
                    continue;
                };
                let fits = !tiles.is_empty()
                    && tiles.iter().all(|&pos| {
                        !spared.contains(&pos)
                            && !map.cover(pos).is_some_and(|cover| cover.is_water())
                            && neighbourhood(pos, SPACING)
                                .all(|near| !map.rubble.contains_key(&near))
                    });
                if fits && bury(map, &tiles, params.effort.max(1), &mut baseline) {
                    return Some(tiles);
                }
            }
            dry[kind] = true;
            None
        });
        placed.extend(found);
    }
    placed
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
}

/// Drops rubble on `tiles`. Given a `baseline`, it refuses to cut off anything
/// reachable in it, and otherwise brings it up to date.
fn bury(map: &mut Map, tiles: &[TilePos], effort: u32, baseline: &mut Option<Reach>) -> bool {
    for &pos in tiles {
        map.rubble.insert(pos, effort);
    }
    let Some(before) = baseline else {
        return true;
    };
    // Rubble only ever shrinks what is reachable, so counting is enough: all
    // that may disappear are the buried tiles themselves.
    let buried = tiles.iter().filter(|&&pos| before.tiles.contains(pos)).count();
    let passable = map.passable_grid();
    let reached = passable.fill([map.entrance()]);
    if reached.len() + buried == before.tiles.len()
        && map.locations_reached_in(&passable) == before.locations
    {
        before.tiles = reached;
        true
    } else {
        for pos in tiles {
            map.rubble.remove(pos);
        }
        false
    }
}

/// A slab across the corridor at `at`, `depth` tiles long, or nothing if no
/// slab there would actually block the way.
fn corridor_slab(map: &Map, at: TilePos, depth: i32) -> Option<Vec<TilePos>> {
    let corridor = |p: TilePos| map.tiles.get(&p) == Some(&Tile::Corridor);
    // Corridor tiles in a straight line through `from`, along one axis.
    let line = |from: TilePos, (dx, dy): (i32, i32)| -> Vec<TilePos> {
        let walk = |sign: i32| {
            (1..)
                .map(move |n| from.offset(sign * n * dx, sign * n * dy))
                .take_while(|&p| corridor(p))
        };
        walk(-1).chain([from]).chain(walk(1)).collect()
    };
    // The corridor runs along whichever axis it extends further on.
    let (along, across) = if line(at, (1, 0)).len() >= line(at, (0, 1)).len() {
        ((1, 0), (0, 1))
    } else {
        ((0, 1), (1, 0))
    };
    let widest = map.corridor_width as usize + 2;
    let mut slab = HashSet::new();
    let mut tiles = Vec::new();
    for n in 0..depth {
        let step = at.offset(n * along.0, n * along.1);
        if !corridor(step) {
            break;
        }
        let section = line(step, across);
        if section.len() > widest {
            return None; // a junction or a bend; too big to fill neatly
        }
        for pos in section {
            if slab.insert(pos) {
                tiles.push(pos);
            }
        }
    }

    // It blocks only if the two ends cannot walk around it close by.
    let beside = |sign: i32| -> Vec<TilePos> {
        tiles
            .iter()
            .map(|p| p.offset(sign * along.0, sign * along.1))
            .filter(|p| !slab.contains(p) && map.is_passable(*p))
            .collect()
    };
    let (front, back) = (beside(-1), beside(1));
    if front.is_empty() || back.is_empty() {
        return None;
    }
    let reach = (3 * map.corridor_width + depth) as u32;
    let mut seen: HashSet<TilePos> = front.iter().copied().collect();
    let mut queue = front;
    while let Some(pos) = queue.pop() {
        for (dx, dy) in SIDES {
            let next = pos.offset(dx, dy);
            if next.x.abs_diff(at.x).max(next.y.abs_diff(at.y)) <= reach
                && !slab.contains(&next)
                && map.is_passable(next)
                && seen.insert(next)
            {
                queue.push(next);
            }
        }
    }
    (!back.iter().any(|p| seen.contains(p))).then_some(tiles)
}

/// A ragged heap of rubble on the location floor around `at`.
fn heap(map: &Map, rng: &mut Rng, at: TilePos) -> Vec<TilePos> {
    let radius = rng.range(1, 2);
    neighbourhood(at, radius + 1)
        .filter(|p| {
            let distance = (p.x.abs_diff(at.x) + p.y.abs_diff(at.y)) as i32;
            // Solid in the middle, patchy around the edge.
            distance <= radius || (distance == radius + 1 && rng.chance(40))
        })
        .filter(|p| map.tiles.get(p) == Some(&Tile::Room))
        .collect()
}
