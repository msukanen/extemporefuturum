//! The player, walking a [Map].
//!
//! Like the map, this is plain Rust with no Godot types. Positions are in
//! tiles, and a tile `x`, `y` is the unit square centred on those coordinates.

use crate::body::{BODY_RADIUS, Body};
use crate::combat::{Fighter, Stats};
use crate::map::{Cover, Map, TilePos};
use crate::strength;

/// Radius of the player's body.
pub const PLAYER_RADIUS: f32 = BODY_RADIUS;
/// Tiles covered per second on dry floor.
pub const WALK_SPEED: f32 = 5.0;
/// How far from the middle of the body digging reaches.
pub const DIG_REACH: f32 = 1.0;
/// The strength a player starts with.
pub const PLAYER_STRENGTH: u32 = 10;
/// What a player starts a fight with, bare-handed.
pub const PLAYER_STATS: Stats =
    Stats { hit_points: 100, attack: 8, attack_speed: 1.5, melee_range: 0.4 };

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Player {
    pub(crate) body: Body,
    pub(crate) fighter: Fighter,
    strength: u32,
}

impl Player {
    /// A player standing in the middle of `pos`.
    pub const fn at(pos: TilePos) -> Self {
        Self {
            body: Body::at(pos),
            fighter: Fighter::new(PLAYER_STATS),
            strength: PLAYER_STRENGTH,
        }
    }

    pub const fn stats(&self) -> Stats {
        self.fighter.stats()
    }

    /// Changes what they fight with, leaving them unhurt.
    pub fn set_stats(&mut self, stats: Stats) {
        self.fighter = Fighter::new(stats);
    }

    /// What is left of them; none once they are dead.
    pub const fn hit_points(&self) -> u32 {
        self.fighter.hit_points()
    }

    /// The dead neither walk, dig nor get in anyone's way.
    pub const fn is_alive(&self) -> bool {
        self.fighter.is_alive()
    }

    /// Takes off hit points. True if that was the end of them.
    pub fn hurt(&mut self, damage: u32) -> bool {
        self.fighter.hurt(damage)
    }

    /// Gives back hit points, up to what they have unhurt. Nothing helps the
    /// dead. Returns how many were given back.
    pub fn heal(&mut self, amount: u32) -> u32 {
        self.fighter.heal(amount)
    }

    /// Puts them in the middle of `pos`, as they are.
    pub fn move_to(&mut self, pos: TilePos) {
        self.body = Body::at(pos);
    }

    /// What settles who gives way when pushing against another.
    pub const fn strength(&self) -> u32 {
        self.strength
    }

    /// Changes the strength, clamped to `1..=MAX_STRENGTH`.
    pub fn set_strength(&mut self, strength: u32) {
        self.strength = strength::clamped(strength);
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
        (self.body.x, self.body.y)
    }

    /// The tile under the middle of the body.
    pub fn tile(&self) -> TilePos {
        self.body.tile()
    }

    /// The share of [WALK_SPEED] the ground underfoot allows.
    pub fn pace(&self, map: &Map) -> f32 {
        self.body.pace(map)
    }

    /// Walks for `seconds` towards `dx`, `dy`, sliding along whatever is in the
    /// way. A direction longer than 1 is shortened to 1, so that diagonals are
    /// no faster; a shorter one walks slower.
    pub fn walk(&mut self, map: &Map, dx: f32, dy: f32, seconds: f32) {
        if self.is_alive() {
            self.body.walk(map, dx, dy, WALK_SPEED, seconds);
        }
    }

    /// Whether the whole body is on passable ground.
    pub fn fits(&self, map: &Map) -> bool {
        self.body.fits(map)
    }

    /// Whether any of the body is over the tile `pos`.
    pub fn overlaps(&self, pos: TilePos) -> bool {
        self.body.overlaps(pos)
    }

    /// Whether the tile `pos` is close enough to dig at.
    pub fn can_reach(&self, pos: TilePos) -> bool {
        self.is_alive() && self.body.distance_to(pos) <= DIG_REACH
    }

    /// Gets the body out of anything it has ended up in, such as fallen rocks:
    /// to the nearest open ground that can be got at without crossing solid
    /// rock, or failing that the way in. Returns whether it had to move.
    pub fn get_clear(&mut self, map: &Map) -> bool {
        if self.fits(map) {
            return false;
        }
        if !self.body.get_clear(map) {
            self.body = Self::spawn(map).body;
        }
        true
    }
}
