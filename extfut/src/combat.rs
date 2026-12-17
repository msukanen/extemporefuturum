//! Hit points, and blows traded at close quarters.
//!
//! Blows are the fighter's own attack plus what they wield, less what the one
//! struck wears. Like the map, this is plain Rust with no Godot types.

use crate::body::Body;
use crate::map::{Map, TilePos};

/// What somebody brings to a fight.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Stats {
    /// Damage it takes to kill them when unhurt; at least 1.
    pub hit_points: u32,
    /// Hit points one of their unarmed blows takes off.
    pub attack: u32,
    /// Blows a second. Whoever has none never strikes.
    pub attack_speed: f32,
    /// How far their blows land, in tiles from the edge of their own body to
    /// the edge of the other's. Small things reach less far than big ones.
    pub melee_range: f32,
}

/// What equipment adds to somebody's [Stats]. Nobody's own stats change by it.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Gear {
    /// Added to the damage of a blow.
    pub attack: u32,
    /// What the blows a second are multiplied by.
    pub speed: f32,
    /// Added to how far a blow lands, in tiles.
    pub reach: f32,
    /// Percent taken off the damage of blows suffered, at most [MOST_PROTECTION].
    pub protection: u32,
}

impl Gear {
    /// Nothing but what they were born with.
    pub const NONE: Self = Self { attack: 0, speed: 1.0, reach: 0.0, protection: 0 };
}

/// No armor takes off more of a blow than this share, in percent.
pub const MOST_PROTECTION: u32 = 80;

/// Who a blow can land on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Player,
    Enemy,
    Critter,
}

/// A blow that landed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blow {
    /// Who took it.
    pub target: Target,
    /// Where whoever took it stood.
    pub at: (f32, f32),
    pub damage: u32,
    /// Whether it killed.
    pub fatal: bool,
    /// Experience the player got for it: none unless they killed with it.
    pub experience: u32,
}

/// Slack for rounding when seeing whether it is time for another blow.
const ON_TIME: f32 = 0.0001;

/// The state of somebody who can strike and be struck.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Fighter {
    /// Their own, without what they carry.
    stats: Stats,
    gear: Gear,
    hit_points: u32,
    /// Seconds until the next blow; ready at zero or below.
    wait: f32,
}

impl Fighter {
    /// Unhurt and ready to strike.
    pub const fn new(mut stats: Stats) -> Self {
        if stats.hit_points == 0 {
            stats.hit_points = 1;
        }
        Self { stats, gear: Gear::NONE, hit_points: stats.hit_points, wait: 0.0 }
    }

    /// What they fight with, equipment included. Hit points stay their own.
    pub fn stats(&self) -> Stats {
        Stats {
            hit_points: self.stats.hit_points,
            attack: self.stats.attack.saturating_add(self.gear.attack),
            attack_speed: self.stats.attack_speed * self.gear.speed,
            melee_range: self.stats.melee_range + self.gear.reach,
        }
    }

    /// Takes up new equipment in place of the old.
    pub fn equip(&mut self, gear: Gear) {
        self.gear = gear;
    }

    /// What a blow of `damage` takes off, once armor has had its say: always at
    /// least 1, short of a blow that does nothing at all.
    pub fn taken(&self, damage: u32) -> u32 {
        let through = 100 - self.gear.protection.min(MOST_PROTECTION);
        if damage == 0 {
            return 0;
        }
        let left = (u64::from(damage) * u64::from(through)).div_ceil(100).max(1);
        left as u32
    }

    /// What is left of them.
    pub const fn hit_points(&self) -> u32 {
        self.hit_points
    }

    pub const fn is_alive(&self) -> bool {
        self.hit_points > 0
    }

    /// Gives back hit points, up to what they have unhurt. Nothing helps the
    /// dead. Returns how many were given back.
    pub fn heal(&mut self, amount: u32) -> u32 {
        if !self.is_alive() {
            return 0;
        }
        let gained = amount.min(self.stats.hit_points - self.hit_points);
        self.hit_points += gained;
        gained
    }

    /// Makes them harder to kill and to withstand. The hit points added come
    /// filled, but what was missing stays missing. Nothing changes the dead.
    pub fn toughen(&mut self, hit_points: u32, attack: u32) {
        if !self.is_alive() {
            return;
        }
        let whole = self.stats.hit_points.saturating_add(hit_points);
        self.hit_points += whole - self.stats.hit_points;
        self.stats.hit_points = whole;
        self.stats.attack = self.stats.attack.saturating_add(attack);
    }

    /// Takes off hit points that no armor stops, as from drowning.
    pub fn wound(&mut self, damage: u32) {
        self.hit_points = self.hit_points.saturating_sub(damage);
    }

    /// Takes off hit points, less what armor stops (see [Fighter::taken]). True
    /// if that was the end of them.
    pub fn hurt(&mut self, damage: u32) -> bool {
        let was_alive = self.is_alive();
        self.hit_points = self.hit_points.saturating_sub(self.taken(damage));
        was_alive && !self.is_alive()
    }

    /// Whether a blow struck from `own` would land on `other`: it has to be
    /// within range, with nothing solid in between.
    pub fn reaches(&self, map: &Map, own: &Body, other: &Body) -> bool {
        let apart = (own.x - other.x).hypot(own.y - other.y);
        apart <= own.radius + other.radius + self.stats().melee_range
            && clear_between(map, (own.x, own.y), (other.x, other.y))
    }

    /// Lets time pass towards being ready again.
    pub fn recover(&mut self, seconds: f32) {
        if self.wait > ON_TIME {
            self.wait -= seconds;
        }
    }

    pub fn is_ready(&self) -> bool {
        self.wait <= ON_TIME && self.stats().attack_speed > 0.0
    }

    /// Lands a blow on `other`, after which it takes a while to be ready again.
    /// True if it killed.
    pub fn strike(&mut self, other: &mut Self) -> bool {
        self.strike_for(other, self.stats().attack)
    }

    /// Lands a blow that does `damage`, which need not be all it could.
    pub fn strike_for(&mut self, other: &mut Self, damage: u32) -> bool {
        // Whatever this blow came late by counts towards the next.
        self.wait += self.stats().attack_speed.recip();
        other.hurt(damage)
    }

    /// Passes up the chance to strike. Time with nobody to hit is not saved up.
    pub fn hold_back(&mut self) {
        self.wait = 0.0;
    }
}

/// Whether the straight line between two points misses everything solid, not
/// even grazing a corner.
pub(crate) fn clear_between(map: &Map, from: (f32, f32), to: (f32, f32)) -> bool {
    // The tiles whose squares come within the line's extent.
    let span = |a: f32, b: f32| (a.min(b) - 0.5).ceil() as i32..=(a.max(b) + 0.5).floor() as i32;
    span(from.1, to.1)
        .flat_map(|y| span(from.0, to.0).map(move |x| TilePos::new(x, y)))
        .all(|pos| map.is_passable(pos) || !meets(pos, from, to))
}

/// Whether the line between two points touches the square of the tile `pos`.
fn meets(pos: TilePos, from: (f32, f32), to: (f32, f32)) -> bool {
    // The stretch of the line, from 0 to 1, that is within the square.
    let (mut enters, mut leaves) = (0.0_f32, 1.0_f32);
    for (start, end, middle) in [(from.0, to.0, pos.x), (from.1, to.1, pos.y)] {
        let (low, high) = (middle as f32 - 0.5, middle as f32 + 0.5);
        let way = end - start;
        if way == 0.0 {
            if start < low || start > high {
                return false;
            }
        } else {
            let (a, b) = ((low - start) / way, (high - start) / way);
            enters = enters.max(a.min(b));
            leaves = leaves.min(a.max(b));
        }
    }
    enters <= leaves
}
