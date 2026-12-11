//! The round body that the player and others move about a [Map] in.
//!
//! Positions are in tiles, and a tile `x`, `y` is the unit square centred on
//! those coordinates.

use std::collections::{HashSet, VecDeque};

use crate::map::{Cover, Map, TilePos};

/// Radius of the body of the player and others of their size. Under half a tile,
/// so any gap one tile wide can be passed.
pub const BODY_RADIUS: f32 = 0.35;
/// Longest single step of a walk, short enough never to skip into a wall.
const STRIDE: f32 = 0.1;
/// Extra room left when pushed out of something, against rounding errors.
const SKIN: f32 = 0.0001;

/// However slowed, a body keeps at least this share of its speed.
const MOST_SLOWED: f32 = 0.05;

/// The share of its speed ground allows to one who swims as most do.
pub(crate) fn walking_pace(cover: Option<Cover>) -> f32 {
    crate::swimming::pace(cover, 0, false)
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Body {
    pub x: f32,
    pub y: f32,
    /// No more than [BODY_RADIUS], nor under half that.
    pub radius: f32,
}

impl Body {
    /// A body of the usual size in the middle of `pos`.
    pub const fn at(pos: TilePos) -> Self {
        Self::sized(pos, BODY_RADIUS)
    }

    /// A body of the given radius in the middle of `pos`.
    pub const fn sized(pos: TilePos, radius: f32) -> Self {
        Self { x: pos.x as f32, y: pos.y as f32, radius }
    }

    /// The tile under the middle of the body.
    pub fn tile(&self) -> TilePos {
        tile_at(self.x, self.y)
    }

    /// The share of its speed the ground underfoot allows, for those who do not
    /// swim any better than most (see [crate::swimming] for those who do).
    pub fn pace(&self, map: &Map) -> f32 {
        walking_pace(map.cover(self.tile()))
    }

    /// Walks for `seconds` towards `dx`, `dy` at `speed` tiles per second on dry
    /// floor, sliding along whatever is in the way. A direction longer than 1 is
    /// shortened to 1, so that diagonals are no faster; a shorter one walks
    /// slower.
    pub fn walk(&mut self, map: &Map, dx: f32, dy: f32, speed: f32, seconds: f32) {
        self.walk_with(map, dx, dy, speed, seconds, walking_pace);
    }

    /// Like [Body::walk], but with `pace` saying what share of `speed` the cover
    /// underfoot allows.
    pub fn walk_with(
        &mut self,
        map: &Map,
        dx: f32,
        dy: f32,
        speed: f32,
        seconds: f32,
        pace: impl Fn(Option<Cover>) -> f32,
    ) {
        let length = dx.hypot(dy);
        if !length.is_finite() || length == 0.0 || !seconds.is_finite() || speed <= 0.0 {
            return;
        }
        let (dx, dy) = (dx / length.max(1.0), dy / length.max(1.0));
        let mut left = seconds;
        while left > 0.0 {
            let speed = speed * pace(map.cover(self.tile())).max(MOST_SLOWED);
            let time = left.min(STRIDE / speed);
            self.shift(map, dx * speed * time, dy * speed * time);
            left -= time;
        }
    }

    /// Moves by a short way, less than the body's radius, stopping at whatever is
    /// in the way.
    pub fn shift(&mut self, map: &Map, dx: f32, dy: f32) {
        if let Some((x, y)) = pushed_clear(map, self.x + dx, self.y + dy, self.radius) {
            (self.x, self.y) = (x, y);
        }
    }

    /// Moves by a way no longer than two bodies are wide, in steps short enough
    /// for [Body::shift].
    fn nudge(&mut self, map: &Map, dx: f32, dy: f32) {
        for _ in 0..4 {
            self.shift(map, dx / 4.0, dy / 4.0);
        }
    }

    /// How far this body and `other` reach into each other.
    pub fn depth(&self, other: &Self) -> f32 {
        (self.radius + other.radius - (self.x - other.x).hypot(self.y - other.y)).max(0.0)
    }

    /// How far to move this body for it to be clear of `other`, if it is not.
    fn way_clear_of(&self, other: &Self) -> Option<(f32, f32)> {
        let (dx, dy) = (self.x - other.x, self.y - other.y);
        let distance = dx.hypot(dy);
        let width = self.radius + other.radius;
        if distance >= width {
            return None;
        }
        // Bodies exactly on top of each other part along `x`.
        Some(if distance == 0.0 {
            (width, 0.0)
        } else {
            let share = (width - distance) / distance;
            (dx * share, dy * share)
        })
    }

    /// Whether the whole body is on passable ground.
    pub fn fits(&self, map: &Map) -> bool {
        map.is_passable(self.tile())
            && deepest_overlap(map, self.x, self.y, self.radius).is_none()
    }

    /// Whether any of the body is over the tile `pos`.
    pub fn overlaps(&self, pos: TilePos) -> bool {
        self.distance_to(pos) < self.radius
    }

    /// From the middle of the body to the nearest point of the tile `pos`.
    pub fn distance_to(&self, pos: TilePos) -> f32 {
        distance_to(pos, self.x, self.y)
    }

    /// Gets the body out of anything it has ended up in, such as fallen rocks:
    /// to the nearest open ground that can be got at without crossing solid
    /// rock. False if there is no such ground.
    pub fn get_clear(&mut self, map: &Map) -> bool {
        if self.fits(map) {
            return true;
        }
        let nudged = map
            .is_passable(self.tile())
            .then(|| pushed_clear(map, self.x, self.y, self.radius))
            .flatten();
        if let Some((x, y)) = nudged {
            (self.x, self.y) = (x, y);
            return true;
        }
        let open = nearest_open(map, self.tile());
        if let Some(pos) = open {
            *self = Self::sized(pos, self.radius);
        }
        open.is_some()
    }
}

/// Eases apart two bodies that overlap. `first` is moved by `share` of what it
/// takes, and `second` by the rest.
///
/// What walls keep one from doing, the other makes up for, but a body with no
/// part of its own to take is left where it is. `first_makes_up` has `first`
/// make up for `second` even then.
pub(crate) fn ease_apart(
    map: &Map,
    first: &mut Body,
    second: &mut Body,
    share: f32,
    first_makes_up: bool,
) {
    let Some((dx, dy)) = first.way_clear_of(second) else {
        return;
    };
    first.nudge(map, dx * share, dy * share);
    second.nudge(map, -dx * (1.0 - share), -dy * (1.0 - share));
    if (first_makes_up || share > 0.0)
        && let Some((dx, dy)) = first.way_clear_of(second)
    {
        first.nudge(map, dx, dy);
    }
    if share < 1.0
        && let Some((dx, dy)) = first.way_clear_of(second)
    {
        second.nudge(map, -dx, -dy);
    }
}

pub(crate) fn tile_at(x: f32, y: f32) -> TilePos {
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
fn deepest_overlap(map: &Map, x: f32, y: f32, radius: f32) -> Option<TilePos> {
    let middle = tile_at(x, y);
    // A body under a tile wide reaches no further than the neighbouring tiles.
    (-1..=1)
        .flat_map(|dy| (-1..=1).map(move |dx| middle.offset(dx, dy)))
        .filter(|&pos| !map.is_passable(pos))
        .map(|pos| (distance_to(pos, x, y), pos))
        .filter(|&(distance, _)| distance < radius)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, pos)| pos)
}

/// Where a body put at `x`, `y` ends up once pushed out of what it overlaps.
/// `None` if there is no getting it clear.
fn pushed_clear(map: &Map, mut x: f32, mut y: f32, radius: f32) -> Option<(f32, f32)> {
    // A corner takes two pushes; the others are to spare.
    for _ in 0..4 {
        // Deepest first, which keeps the seams of a flat wall from snagging.
        let Some(pos) = deepest_overlap(map, x, y, radius) else {
            return map.is_passable(tile_at(x, y)).then_some((x, y));
        };
        let (near_x, near_y) = closest_point(pos, x, y);
        let distance = (x - near_x).hypot(y - near_y);
        if distance == 0.0 {
            return None;
        }
        let reach = (radius + SKIN) / distance;
        (x, y) = (near_x + (x - near_x) * reach, near_y + (y - near_y) * reach);
    }
    None
}

/// The passable tile fewest steps from `start` through floor, water, props and
/// rubble.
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
