//! The player: a round body walking a [Map].
//!
//! Like the map, this is plain Rust with no Godot types. Positions are in
//! tiles, and a tile `x`, `y` is the unit square centred on those coordinates.

use std::collections::{HashSet, VecDeque};

use crate::map::{Cover, Map, TilePos};

/// Radius of the player's body. Under half a tile, so any gap one tile wide can
/// be passed.
pub const PLAYER_RADIUS: f32 = 0.35;
/// Tiles covered per second on dry floor.
pub const WALK_SPEED: f32 = 5.0;
/// How far from the middle of the body digging reaches.
pub const DIG_REACH: f32 = 1.0;
/// Longest single step of a walk, short enough never to skip into a wall.
const STRIDE: f32 = 0.1;
/// Extra room left when pushed out of something, against rounding errors.
const SKIN: f32 = 0.0001;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Player {
    x: f32,
    y: f32,
}

impl Player {
    /// A player standing in the middle of `pos`.
    pub const fn at(pos: TilePos) -> Self {
        Self { x: pos.x as f32, y: pos.y as f32 }
    }

    /// A player at the way in: on the dry floor of the first location, as near
    /// its anchor as there is any. Wet floor will do if none is dry, and the
    /// anchor itself if the whole location is under water.
    pub fn spawn(map: &Map) -> Self {
        let anchor = map.entrance();
        let dry = map
            .locations()
            .first()
            .into_iter()
            .flat_map(|location| location.cells())
            .filter(|&pos| map.is_passable(pos) && !map.cover(pos).is_some_and(Cover::is_water))
            .min_by_key(|&pos| {
                let away = pos.x.abs_diff(anchor.x) + pos.y.abs_diff(anchor.y);
                (map.cover(pos).is_some(), away, pos)
            });
        Self::at(dry.unwrap_or(anchor))
    }

    /// The middle of the body.
    pub const fn position(&self) -> (f32, f32) {
        (self.x, self.y)
    }

    /// The tile under the middle of the body.
    pub fn tile(&self) -> TilePos {
        tile_at(self.x, self.y)
    }

    /// The share of [WALK_SPEED] the ground underfoot allows.
    ///
    /// Placeholder figures: swimming skill and stamina are to have their say.
    pub fn pace(&self, map: &Map) -> f32 {
        match map.cover(self.tile()) {
            None => 1.0,
            Some(Cover::Wet) => 0.8,
            Some(Cover::Shallow) => 0.55,
            Some(Cover::Deep) => 0.35,
        }
    }

    /// Walks for `seconds` towards `dx`, `dy`, sliding along whatever is in the
    /// way. A direction longer than 1 is shortened to 1, so that diagonals are
    /// no faster; a shorter one walks slower.
    pub fn walk(&mut self, map: &Map, dx: f32, dy: f32, seconds: f32) {
        let length = dx.hypot(dy);
        if !length.is_finite() || length == 0.0 || !seconds.is_finite() {
            return;
        }
        let (dx, dy) = (dx / length.max(1.0), dy / length.max(1.0));
        let mut left = seconds;
        while left > 0.0 {
            let speed = WALK_SPEED * self.pace(map);
            let time = left.min(STRIDE / speed);
            let (x, y) = (self.x + dx * speed * time, self.y + dy * speed * time);
            if let Some((x, y)) = pushed_clear(map, x, y) {
                (self.x, self.y) = (x, y);
            }
            left -= time;
        }
    }

    /// Whether the whole body is on passable ground.
    pub fn fits(&self, map: &Map) -> bool {
        map.is_passable(self.tile()) && deepest_overlap(map, self.x, self.y).is_none()
    }

    /// Whether any of the body is over the tile `pos`.
    pub fn overlaps(&self, pos: TilePos) -> bool {
        distance_to(pos, self.x, self.y) < PLAYER_RADIUS
    }

    /// Whether the tile `pos` is close enough to dig at.
    pub fn can_reach(&self, pos: TilePos) -> bool {
        distance_to(pos, self.x, self.y) <= DIG_REACH
    }

    /// Gets the body out of anything it has ended up in, such as fallen rocks:
    /// to the nearest open ground that can be got at without crossing solid
    /// rock, or failing that the way in. Returns whether it had to move.
    pub fn get_clear(&mut self, map: &Map) -> bool {
        if self.fits(map) {
            return false;
        }
        let nudged = map
            .is_passable(self.tile())
            .then(|| pushed_clear(map, self.x, self.y))
            .flatten();
        match nudged {
            Some((x, y)) => (self.x, self.y) = (x, y),
            None => {
                *self = nearest_open(map, self.tile()).map_or_else(|| Self::spawn(map), Self::at);
            }
        }
        true
    }
}

fn tile_at(x: f32, y: f32) -> TilePos {
    TilePos::new(x.round() as i32, y.round() as i32)
}

/// The point of the tile `pos` nearest to `x`, `y`.
fn closest_point(pos: TilePos, x: f32, y: f32) -> (f32, f32) {
    let (left, top) = (pos.x as f32 - 0.5, pos.y as f32 - 0.5);
    (x.clamp(left, left + 1.0), y.clamp(top, top + 1.0))
}

fn distance_to(pos: TilePos, x: f32, y: f32) -> f32 {
    let (near_x, near_y) = closest_point(pos, x, y);
    (x - near_x).hypot(y - near_y)
}

/// The impassable tile a body centred on `x`, `y` sticks furthest into.
fn deepest_overlap(map: &Map, x: f32, y: f32) -> Option<TilePos> {
    let middle = tile_at(x, y);
    // A body under a tile wide reaches no further than the neighbouring tiles.
    (-1..=1)
        .flat_map(|dy| (-1..=1).map(move |dx| middle.offset(dx, dy)))
        .filter(|&pos| !map.is_passable(pos))
        .map(|pos| (distance_to(pos, x, y), pos))
        .filter(|&(distance, _)| distance < PLAYER_RADIUS)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, pos)| pos)
}

/// Where a body put at `x`, `y` ends up once pushed out of what it overlaps.
/// `None` if there is no getting it clear.
fn pushed_clear(map: &Map, mut x: f32, mut y: f32) -> Option<(f32, f32)> {
    // A corner takes two pushes; the others are to spare.
    for _ in 0..4 {
        // Deepest first, which keeps the seams of a flat wall from snagging.
        let Some(pos) = deepest_overlap(map, x, y) else {
            return map.is_passable(tile_at(x, y)).then_some((x, y));
        };
        let (near_x, near_y) = closest_point(pos, x, y);
        let distance = (x - near_x).hypot(y - near_y);
        if distance == 0.0 {
            return None;
        }
        let reach = (PLAYER_RADIUS + SKIN) / distance;
        (x, y) = (near_x + (x - near_x) * reach, near_y + (y - near_y) * reach);
    }
    None
}

/// The passable tile fewest steps from `start` through floor, water and rubble.
fn nearest_open(map: &Map, start: TilePos) -> Option<TilePos> {
    let hollow = |pos: TilePos| {
        map.tile(pos).is_some() || map.cover(pos).is_some_and(Cover::is_water)
    };
    let mut queue = VecDeque::from([start]);
    let mut seen = HashSet::from([start]);
    while let Some(pos) = queue.pop_front() {
        if map.is_passable(pos) {
            return Some(pos);
        }
        for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
            let next = pos.offset(dx, dy);
            if hollow(next) && seen.insert(next) {
                queue.push_back(next);
            }
        }
    }
    None
}
