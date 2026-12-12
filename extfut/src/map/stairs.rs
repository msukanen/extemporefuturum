//! Stairs between levels. The way up stands at the way in, and the way down
//! in the place that is farthest to walk to from there.

use std::collections::{HashMap, VecDeque};

use super::{Map, Tile, TilePos};
use crate::player::Player;

/// Which way a flight of stairs leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Way {
    Up,
    Down,
}

/// Which stairs a map is to have.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StairParams {
    pub up: bool,
    pub down: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct Stairs {
    pub up: Option<TilePos>,
    pub down: Option<TilePos>,
}

/// Gives `map` the stairs asked for that it does not have yet.
pub(super) fn build(map: &mut Map, params: &StairParams) {
    if params.up && map.stairs.up.is_none() {
        let spot = Player::spawn(map).tile();
        map.stairs.up = Some(spot);
        map.covers.remove(&spot);
    }
    if params.down && map.stairs.down.is_none() {
        map.stairs.down = way_down(map);
        if let Some(spot) = map.stairs.down {
            map.covers.remove(&spot);
        }
    }
}

/// Where the way down goes: in the location farthest to walk to, or with no
/// other to choose, on the farthest floor there is.
fn way_down(map: &Map) -> Option<TilePos> {
    let start = Player::spawn(map).tile();
    let far = distances(map, start);
    let fits = |pos: &TilePos| {
        *pos != start
            && Some(*pos) != map.stairs.up
            && map.tile(*pos).is_some()
            && map.cover(*pos).is_none_or(|cover| cover == super::Cover::Wet)
            && map.rubble(*pos).is_none()
            && !map.has_prop(*pos)
            && far.contains_key(pos)
    };
    map.locations()
        .iter()
        .skip(1)
        .filter_map(|location| {
            let anchor = location.anchor();
            location.cells().filter(|pos| fits(pos)).min_by_key(|pos| {
                (pos.x.abs_diff(anchor.x) + pos.y.abs_diff(anchor.y), *pos)
            })
        })
        .max_by_key(|pos| (far[pos], *pos))
        .or_else(|| {
            let floor = map.tiles().filter(|&(_, tile)| tile == Tile::Room).map(|(pos, _)| pos);
            floor.filter(|pos| fits(pos)).max_by_key(|pos| (far[pos], *pos))
        })
}

/// Steps from `start` to every tile that can be got to, chasms taken as
/// bridged.
fn distances(map: &Map, start: TilePos) -> HashMap<TilePos, u32> {
    let mut far = HashMap::from([(start, 0)]);
    let mut queue = VecDeque::from([start]);
    while let Some(pos) = queue.pop_front() {
        let next_far = far[&pos] + 1;
        for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
            let next = pos.offset(dx, dy);
            let open = (map.is_passable(next) || map.is_chasm(next)) && !far.contains_key(&next);
            if open {
                far.insert(next, next_far);
                queue.push_back(next);
            }
        }
    }
    far
}
