//! Secret rooms: small rooms behind a stretch of wall that looks like any
//! other, and no part of the floor until it has been found.

use super::{Map, Tile, TilePos};
use crate::rng::Rng;

/// Most secret rooms one map can have.
pub const MAX_SECRETS: u32 = 6;
/// How far a room reaches back from its door.
const DEPTH: i32 = 3;
/// How far from the way in a door must be.
const AWAY_FROM_WAY_IN: i32 = 4;

/// How many secret rooms to hide.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SecretParams {
    pub count: u32,
}

/// One secret room.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Secret {
    /// The stretch of wall that gives way, as wide as the corridors.
    door: Vec<TilePos>,
    room: Vec<TilePos>,
    /// What a search skill has to beat, from 0 to 99.
    difficulty: u32,
    /// What settles the contents of the room.
    loot_seed: u64,
    found: bool,
}

impl Secret {
    pub fn door(&self) -> &[TilePos] {
        &self.door
    }

    pub fn room(&self) -> &[TilePos] {
        &self.room
    }

    pub const fn difficulty(&self) -> u32 {
        self.difficulty
    }

    pub const fn loot_seed(&self) -> u64 {
        self.loot_seed
    }

    pub const fn is_found(&self) -> bool {
        self.found
    }
}

/// Hides up to `params.count` rooms behind the walls of `map`.
pub(super) fn hide(map: &mut Map, seed: u64, params: &SecretParams) {
    let wanted = params.count.min(MAX_SECRETS) as usize;
    if wanted == 0 {
        return;
    }
    let width = map.corridor_width;
    let way_in = map.entrance();
    let reachable = map.reachable();
    let mut fronts: Vec<TilePos> = reachable.iter().copied().collect();
    // The set's own order says nothing, and a seed must keep its places.
    fronts.sort();
    let mut spots: Vec<(TilePos, (i32, i32))> = fronts
        .iter()
        .flat_map(|&front| [(0, -1), (1, 0), (0, 1), (-1, 0)].map(|way| (front, way)))
        .collect();
    let mut rng = Rng::new(seed);
    let mut hidden: Vec<TilePos> = Vec::new();
    while map.secrets.len() < wanted && !spots.is_empty() {
        let (front, (dx, dy)) = spots.swap_remove(rng.range(0, spots.len() as i32 - 1) as usize);
        if (front.x - way_in.x).abs().max((front.y - way_in.y).abs()) < AWAY_FROM_WAY_IN {
            continue;
        }
        // Across the way in.
        let (ax, ay) = (dy.abs(), dx.abs());
        let at = |ahead: i32, across: i32| front.offset(dx * ahead + ax * across, dy * ahead + ay * across);
        let open = |pos: TilePos| {
            reachable.contains(&pos)
                && map.tile(pos).is_some()
                && map.cover(pos).is_none()
                && map.rubble(pos).is_none()
                && !map.has_prop(pos)
        };
        if !(0..width).all(|across| open(at(0, across))) {
            continue;
        }
        let door: Vec<TilePos> = (0..width).map(|across| at(1, across)).collect();
        let room: Vec<TilePos> = (2..2 + DEPTH)
            .flat_map(|ahead| (-1..=width).map(move |across| (ahead, across)))
            .map(|(ahead, across)| at(ahead, across))
            .collect();
        let taken = |pos: TilePos| {
            map.tile(pos).is_some() || map.cover(pos).is_some() || hidden.contains(&pos)
        };
        let own = |pos: TilePos| door.contains(&pos) || room.contains(&pos);
        // Solid rock all round, but for where the door is come at from.
        let buried = |pos: TilePos, is_door: bool| {
            !taken(pos)
                && (-1..=1).all(|ny| {
                    (-1..=1).all(|nx| {
                        let near = pos.offset(nx, ny);
                        let ahead = (near.x - front.x) * dx + (near.y - front.y) * dy;
                        own(near) || (is_door && ahead <= 0) || !taken(near)
                    })
                })
        };
        if !door.iter().all(|&pos| buried(pos, true)) || !room.iter().all(|&pos| buried(pos, false)) {
            continue;
        }
        hidden.extend(door.iter().chain(&room));
        map.secrets.push(Secret {
            door,
            room,
            difficulty: rng.range(0, 99) as u32,
            loot_seed: rng.range(0, i32::MAX) as u64,
            found: false,
        });
    }
}

/// Opens secret room number `index`: its door and floor become part of the map.
/// Returns whether there was such a room still hidden.
pub(super) fn open(map: &mut Map, index: usize) -> bool {
    let Some(secret) = map.secrets.get_mut(index).filter(|secret| !secret.found) else {
        return false;
    };
    secret.found = true;
    for &pos in &secret.door {
        map.tiles.insert(pos, Tile::Corridor);
    }
    for &pos in &secret.room {
        map.tiles.insert(pos, Tile::Room);
    }
    true
}
