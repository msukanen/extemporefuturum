//! Underground rivers: a layer laid over the finished base map.
//!
//! A river runs from one side of the map to the other, cutting through rock,
//! locations and corridors alike. Its water can be waded or swum, so it never
//! cuts the map in two, and it leaves the floor near it wet.

use std::collections::{BTreeMap, HashSet};

use super::corridor::{StepCost, detours, route};
use super::{Tile, TilePos, neighbourhood, noise};
use crate::rng::{Rng, mix};

/// Widest channel [RiverParams::width] can ask for.
pub const MAX_RIVER_WIDTH: i32 = 12;
/// Furthest [RiverParams::wet_margin] can reach.
pub const MAX_WET_MARGIN: i32 = 6;
/// A fair warning before a river breaks in, in milliseconds. It is longer than
/// for a collapse, as there is more ground to get clear of.
pub const DEFAULT_FLOOD_WARNING_MS: u32 = 6000;

/// How far beyond the map a river starts and ends.
const OVERSHOOT: i32 = 3;
/// How far a river swings to either side of its general course.
const MEANDER_REACH: i32 = 9;
/// Unevenness of the ground the river finds its way through.
const ROUGHNESS: u32 = 80;

/// Something lying over a tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Cover {
    /// Water to swim through. Walkable even where the base map has rock.
    Deep,
    /// Water to wade through, along the edges of a river. Walkable likewise.
    Shallow,
    /// Slippery floor beside water. Only found on base map floor.
    Wet,
    /// A drop nobody walks over. Only found on base map floor.
    Chasm,
    /// Planks laid over a chasm, walked like any floor.
    Bridge,
}

impl Cover {
    pub const fn is_water(self) -> bool {
        matches!(self, Self::Deep | Self::Shallow)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RiverParams {
    /// Chance, out of 100, that a generated map has a river.
    pub chance_percent: u32,
    /// Channel width in tiles, clamped to `1..=MAX_RIVER_WIDTH`. Water has a
    /// deep middle from about 3 tiles up.
    pub width: i32,
    /// How many tiles of floor beside the water are wet, clamped to
    /// `0..=MAX_WET_MARGIN`.
    pub wet_margin: i32,
}

impl Default for RiverParams {
    fn default() -> Self {
        Self { chance_percent: 0, width: 4, wet_margin: 2 }
    }
}

/// A river that has given warning but not yet broken in.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RiverThreat {
    pub(super) seed: u64,
    pub(super) params: RiverParams,
    pub(super) tiles: Vec<TilePos>,
    pub(super) warning_ms: u32,
    pub(super) remaining_ms: u32,
}

impl RiverThreat {
    /// The danger zone: dry tiles that are going to be under water.
    pub fn tiles(&self) -> &[TilePos] {
        &self.tiles
    }

    /// How long the warning was to begin with, in milliseconds.
    pub fn warning_ms(&self) -> u32 {
        self.warning_ms
    }

    /// Time left before the water arrives, in milliseconds.
    pub fn remaining_ms(&self) -> u32 {
        self.remaining_ms
    }
}

/// Runs a new river across `floor`, adding to whatever `covers` already holds.
/// The river passes through one of the `landmarks`, so it always breaks into at
/// least one existing place.
pub(super) fn flood(
    seed: u64,
    params: &RiverParams,
    floor: &BTreeMap<TilePos, Tile>,
    (min, max): (TilePos, TilePos),
    landmarks: &[TilePos],
    covers: &mut BTreeMap<TilePos, Cover>,
) {
    let mut rng = Rng::new(seed);
    let width = params.width.clamp(1, MAX_RIVER_WIDTH);
    let channel = channel(&mut rng, (min, max), landmarks, width);

    for &pos in &channel {
        covers.insert(pos, Cover::Shallow);
    }
    settle_depths(covers);
    wet_banks(floor, &channel, params.wet_margin.clamp(0, MAX_WET_MARGIN), covers);
}

/// The tiles of a new channel from one side of the bounds to the other.
pub(super) fn channel(
    rng: &mut Rng,
    (min, max): (TilePos, TilePos),
    landmarks: &[TilePos],
    width: i32,
) -> Vec<TilePos> {
    let low = min.offset(-OVERSHOOT, -OVERSHOOT);
    let high = max.offset(OVERSHOOT, OVERSHOOT);
    let west_to_east = rng.chance(50);
    // A point in the middle three fifths of a side.
    let mut along_side = |from: i32, to: i32| {
        let inset = (to - from) / 5;
        rng.range(from + inset, to - inset)
    };
    let (source, mouth) = if west_to_east {
        let source = TilePos::new(low.x, along_side(min.y, max.y));
        (source, TilePos::new(high.x, along_side(min.y, max.y)))
    } else {
        let source = TilePos::new(along_side(min.x, max.x), low.y);
        (source, TilePos::new(along_side(min.x, max.x), high.y))
    };
    let via = if landmarks.is_empty() {
        source
    } else {
        landmarks[rng.range(0, landmarks.len() as i32 - 1) as usize]
    };

    let inside = |p: TilePos| (low.x..=high.x).contains(&p.x) && (low.y..=high.y).contains(&p.y);
    let mut stops = detours(rng, source, via, MEANDER_REACH, inside);
    stops.push(via);
    stops.extend(detours(rng, via, mouth, MEANDER_REACH, inside));
    stops.push(mouth);

    let ground = rng.next_u64();
    let mut course = vec![source];
    let mut from = source;
    for stop in stops {
        let leg = route(from, stop, (low, high), 10, 2, |pos| StepCost {
            step: 10 + noise(mix(ground), pos, ROUGHNESS),
            turn: 4,
        });
        course.extend(leg.into_iter().skip(1));
        from = stop;
    }

    let mut seen = HashSet::new();
    course
        .into_iter()
        .flat_map(|step| {
            (0..width).flat_map(move |dy| (0..width).map(move |dx| step.offset(dx, dy)))
        })
        .filter(|&pos| seen.insert(pos))
        .collect()
}

/// Water surrounded by water is deep; water along an edge is shallow.
fn settle_depths(covers: &mut BTreeMap<TilePos, Cover>) {
    let water = |covers: &BTreeMap<TilePos, Cover>, pos: &TilePos| {
        covers.get(pos).is_some_and(|cover| cover.is_water())
    };
    let deep: Vec<TilePos> = covers
        .keys()
        .copied()
        .filter(|&pos| neighbourhood(pos, 1).all(|near| water(covers, &near)))
        .collect();
    for pos in deep {
        covers.insert(pos, Cover::Deep);
    }
}

/// Spreads wetness from the channel over connected floor, so that it does not
/// seep through walls.
fn wet_banks(
    floor: &BTreeMap<TilePos, Tile>,
    channel: &[TilePos],
    margin: i32,
    covers: &mut BTreeMap<TilePos, Cover>,
) {
    let mut front: Vec<TilePos> = channel.to_vec();
    for _ in 0..margin {
        let mut next = Vec::new();
        for pos in front {
            for near in neighbourhood(pos, 1) {
                if floor.contains_key(&near) && !covers.contains_key(&near) {
                    covers.insert(near, Cover::Wet);
                    next.push(near);
                }
            }
        }
        front = next;
    }
}
