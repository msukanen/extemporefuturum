//! Chasms: clefts across the map, laid over the finished base map like a river.
//!
//! A chasm runs from one side of the map to the other, but only opens up where
//! there is floor, so it shows as a gap across rooms and corridors and leaves
//! the rock between them be. Nobody walks over it: it is crossed by bridging it
//! with planks, tile by tile, or by falling in, which leads further down.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::river::channel;
use super::{Tile, TilePos};
use super::Cover;
use crate::rng::Rng;

/// Widest gap [ChasmParams::width] can ask for.
pub const MAX_CHASM_WIDTH: i32 = 8;
/// Planks that make one tile of bridge.
pub const PLANKS_PER_TILE: u32 = 2;
/// How far around the way in a chasm leaves the floor be, so that there is
/// always somewhere to stand.
const CLEAR_OF_WAY_IN: i32 = 3;
/// Most of the floor, in percent, a chasm may take. A wider one that would
/// take more is narrowed, down to none at all.
const MOST_SWALLOWED: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChasmParams {
    /// Chance, out of 100, that a generated map has a chasm.
    pub chance_percent: u32,
    /// How wide the gap is, in tiles, clamped to `1..=MAX_CHASM_WIDTH`.
    pub width: i32,
}

impl Default for ChasmParams {
    fn default() -> Self {
        Self { chance_percent: 0, width: 3 }
    }
}

/// Opens a chasm across `floor`, over whatever `covers` held there, clear of
/// the `way_in`.
pub(super) fn split(
    seed: u64,
    params: &ChasmParams,
    floor: &BTreeMap<TilePos, Tile>,
    bounds: (TilePos, TilePos),
    landmarks: &[TilePos],
    way_in: TilePos,
    covers: &mut BTreeMap<TilePos, Cover>,
) {
    let clear_of_way_in = |pos: &TilePos| {
        (pos.x - way_in.x).abs().max((pos.y - way_in.y).abs()) > CLEAR_OF_WAY_IN
    };
    for width in (1..=params.width.clamp(1, MAX_CHASM_WIDTH)).rev() {
        // The same course each time, only narrower.
        let mut rng = Rng::new(seed);
        let gap: Vec<TilePos> = channel(&mut rng, bounds, landmarks, width)
            .into_iter()
            .filter(|pos| floor.contains_key(pos) && clear_of_way_in(pos))
            .collect();
        if gap.len() * 100 <= floor.len() * MOST_SWALLOWED {
            for pos in gap {
                covers.insert(pos, Cover::Chasm);
            }
            return;
        }
    }
}
