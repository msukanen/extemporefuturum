//! Small harmless creatures. They potter about, sidle away from a player who
//! comes close, and when one gets right up to them bolt for a moment, after
//! which they have to slow down and can be caught up with. They never strike
//! back, and a killed one leaves meat behind.
//!
//! [Horde::update_with](crate::enemy::Horde::update_with) moves them along with
//! everyone else. Like the map, this is plain Rust with no Godot types.

use std::f32::consts::TAU;

use crate::body::{Body, ease_apart};
use crate::combat::{Blow, Fighter, Stats, Target, clear_between};
use crate::ground::Pile;
use crate::item::RAW_MEAT;
use crate::map::{Cover, Map, TilePos};
use crate::player::{PLAYER_RADIUS, Player};
use crate::rng::{Rng, mix};
use crate::strength::give_way;

/// Radius of a critter's body, well under that of a person.
pub const CRITTER_RADIUS: f32 = 0.22;
/// A critter has some hit points and nothing to fight with.
pub const CRITTER_STATS: Stats =
    Stats { hit_points: 12, attack: 0, attack_speed: 0.0, melee_range: 0.0 };
/// Experience there is in killing one.
pub const CRITTER_EXPERIENCE: u32 = 2;
/// What settles who gives way when a critter is pushed.
pub const CRITTER_STRENGTH: u32 = 2;
/// Tiles covered per second on dry floor when nothing is the matter.
pub const POTTER_SPEED: f32 = 0.9;
/// Likewise when edging away from the player.
pub const SIDLE_SPEED: f32 = 2.2;
/// Likewise when bolting, faster than the player.
pub const BOLT_SPEED: f32 = 7.0;
/// Likewise when out of breath after that, far slower than the player.
pub const WINDED_SPEED: f32 = 1.5;
/// A critter edges away from a player in sight this close, middle to middle.
pub const SHY_DISTANCE: f32 = 3.5;
/// One this close sends it bolting, unless it is out of breath.
pub const BOLT_DISTANCE: f32 = 1.8;
/// Most critters one request can place.
pub const MAX_CRITTERS: u32 = 64;

/// Shortest and longest bolt, in tenths of a second.
const BOLT_TENTHS: (i32, i32) = (6, 10);
/// Likewise the time it takes to get its breath back.
const WINDED_TENTHS: (i32, i32) = (18, 26);
/// How much further off than [SHY_DISTANCE] the player must get for a wary
/// critter to settle down again.
const SETTLING: f32 = 0.5;
/// How long a way out is stuck to before looking again.
const COURSE_LASTS: f32 = 0.15;
/// Directions considered when looking for a way out.
const COURSES: u32 = 16;
/// How far along each of them is looked, in steps of this length.
const PROBE: f32 = 0.4;
const PROBES: u32 = 6;
/// How much worse a way out is for each tile it comes closer to the danger on
/// the way.
const BRUSH_COST: f32 = 3.0;
/// How much better the way already taken looks, against dithering.
const STICK: f32 = 0.3;
/// Free tiles wanted between critters when they are placed.
const SPACING: u32 = 3;
/// How far one squeezed between two others moves aside at a time.
const SLIP: f32 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Temper {
    Pottering,
    /// Edging away.
    Wary,
    /// Running for it.
    Bolting,
    /// Out of breath, and unable to bolt.
    Winded,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Critter {
    body: Body,
    fighter: Fighter,
    temper: Temper,
    /// Seconds left of bolting or of being winded.
    timer: f32,
    rng: Rng,
    /// The way it is going; zero while standing.
    heading: (f32, f32),
    /// Seconds before choosing a way again.
    bout: f32,
}

impl Critter {
    /// A critter in the middle of `pos`, with its own run of luck.
    pub fn at(pos: TilePos, seed: u64) -> Self {
        Self {
            body: Body::sized(pos, CRITTER_RADIUS),
            fighter: Fighter::new(CRITTER_STATS),
            temper: Temper::Pottering,
            timer: 0.0,
            rng: Rng::new(seed),
            heading: (0.0, 0.0),
            bout: 0.0,
        }
    }

    pub fn stats(&self) -> Stats {
        self.fighter.stats()
    }

    /// What is left of it.
    pub const fn hit_points(&self) -> u32 {
        self.fighter.hit_points()
    }

    /// The middle of the body.
    pub const fn position(&self) -> (f32, f32) {
        (self.body.x, self.body.y)
    }

    /// The tile under the middle of the body.
    pub fn tile(&self) -> TilePos {
        self.body.tile()
    }

    pub const fn temper(&self) -> Temper {
        self.temper
    }

    /// The way it is going; zero while standing.
    pub const fn heading(&self) -> (f32, f32) {
        self.heading
    }

    /// Whether the whole body is on passable ground.
    pub fn fits(&self, map: &Map) -> bool {
        self.body.fits(map)
    }

    /// Whether any of the body is over the tile `pos`.
    pub fn overlaps(&self, pos: TilePos) -> bool {
        self.body.overlaps(pos)
    }

    /// Sends it bolting, if it has the breath for it and is not at it already.
    fn startle(&mut self) {
        if matches!(self.temper, Temper::Pottering | Temper::Wary) {
            self.temper = Temper::Bolting;
            self.timer = self.tenths(BOLT_TENTHS);
            self.bout = 0.0;
        }
    }

    /// A random time between two numbers of tenths of a second.
    fn tenths(&mut self, (low, high): (i32, i32)) -> f32 {
        self.rng.range(low, high) as f32 / 10.0
    }

    /// Moves for a short while. `danger` is where the player is, if there is one
    /// to mind.
    fn act(&mut self, map: &Map, danger: Option<(f32, f32)>, seconds: f32) {
        // How far off the danger is, while it can be seen.
        let seen = danger
            .filter(|&at| clear_between(map, self.position(), at))
            .map(|at| (distance(self.position(), at), at));
        self.mind(seen.map(|(gap, _)| gap), seconds);
        match (self.temper, seen, danger) {
            // In a panic it runs whether or not it can still see what from.
            (Temper::Bolting, _, Some(from)) => {
                self.flee(map, from, BOLT_SPEED, true, seconds);
            }
            (Temper::Wary, Some((_, from)), _) => {
                self.flee(map, from, SIDLE_SPEED, false, seconds);
            }
            (Temper::Winded, Some((gap, from)), _) if gap <= SHY_DISTANCE => {
                self.flee(map, from, WINDED_SPEED, false, seconds);
            }
            _ => self.potter(map, seconds),
        }
    }

    /// Settles what temper it is in, `gap` being how far off the player is seen.
    fn mind(&mut self, gap: Option<f32>, seconds: f32) {
        if matches!(self.temper, Temper::Bolting | Temper::Winded) {
            self.timer -= seconds;
            if self.timer > 0.0 {
                return;
            }
            self.bout = 0.0;
            if self.temper == Temper::Bolting {
                self.temper = Temper::Winded;
                self.timer = self.tenths(WINDED_TENTHS);
                return;
            }
            self.temper = Temper::Pottering;
        }
        let wary = self.temper == Temper::Wary;
        let limit = if wary { SHY_DISTANCE + SETTLING } else { SHY_DISTANCE };
        match gap {
            Some(gap) if gap <= BOLT_DISTANCE => self.startle(),
            Some(gap) if gap <= limit => {
                if !wary {
                    self.temper = Temper::Wary;
                    self.bout = 0.0;
                }
            }
            _ => {
                if wary {
                    self.temper = Temper::Pottering;
                    self.bout = 0.0;
                }
            }
        }
    }

    /// Ambles about, standing still now and then, and keeping out of water.
    fn potter(&mut self, map: &Map, seconds: f32) {
        self.bout -= seconds;
        if self.bout <= 0.0 {
            self.bout = self.tenths((4, 18));
            self.heading = if self.rng.chance(35) {
                (0.0, 0.0)
            } else {
                course(self.rng.range(0, COURSES as i32 - 1) as u32)
            };
        }
        let (dx, dy) = self.heading;
        let ahead = Body { x: self.body.x + dx * 0.6, y: self.body.y + dy * 0.6, ..self.body };
        if is_water(map, ahead.tile()) && !is_water(map, self.tile()) {
            self.heading = (0.0, 0.0);
        }
        let (dx, dy) = self.heading;
        self.body.walk(map, dx, dy, POTTER_SPEED, seconds);
    }

    /// Makes off from `from`.
    fn flee(&mut self, map: &Map, from: (f32, f32), speed: f32, panic: bool, seconds: f32) {
        self.bout -= seconds;
        if self.bout <= 0.0 {
            self.bout = COURSE_LASTS;
            self.heading = self.way_out(map, from, panic);
        }
        let was = self.position();
        let (dx, dy) = self.heading;
        self.body.walk(map, dx, dy, speed, seconds);
        // Run into something: look again at once.
        let expected = speed * self.body.pace(map) * seconds;
        if (dx, dy) != (0.0, 0.0) && distance(was, self.position()) < expected / 2.0 {
            self.bout = 0.0;
        }
    }

    /// The most promising direction away from `from`. Zero if there is none,
    /// or, short of a panic, none that gets it any further off.
    fn way_out(&self, map: &Map, from: (f32, f32), panic: bool) -> (f32, f32) {
        let gap = distance(self.position(), from);
        // Water is no way out unless it is in it already.
        let wading = is_water(map, self.tile());
        (0..COURSES)
            .filter_map(|n| {
                let (dx, dy) = course(n);
                // How far off it ends up, and how close it comes on the way.
                let (mut end, mut closest) = (None, f32::INFINITY);
                for step in 1..=PROBES {
                    let reach = step as f32 * PROBE;
                    let (x, y) = (self.body.x + dx * reach, self.body.y + dy * reach);
                    let spot = Body { x, y, ..self.body };
                    if !spot.fits(map) || (!wading && is_water(map, spot.tile())) {
                        break;
                    }
                    let off = distance((x, y), from);
                    closest = closest.min(off);
                    end = Some(off);
                }
                let end = end.filter(|&end| panic || end > gap + 0.05)?;
                let brush = (gap - closest).max(0.0);
                let same = dx * self.heading.0 + dy * self.heading.1;
                Some((end - BRUSH_COST * brush + STICK * same, (dx, dy)))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map_or((0.0, 0.0), |(_, way)| way)
    }
}

/// All the critters on a map.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Flock {
    critters: Vec<Critter>,
    /// What the killed have left, not yet taken away.
    remains: Vec<Pile>,
}

impl Flock {
    /// Up to `count` critters on dry floor away from the way in, kept apart from
    /// each other.
    pub fn spawn(map: &Map, seed: u64, count: u32) -> Self {
        let way_in = Player::spawn(map).position();
        let floor: Vec<TilePos> = map
            .tiles()
            .map(|(pos, _)| pos)
            .filter(|&pos| {
                map.is_passable(pos)
                    && map.cover(pos).is_none()
                    && distance((pos.x as f32, pos.y as f32), way_in) > SHY_DISTANCE + 1.0
            })
            .collect();
        let mut rng = Rng::new(seed);
        let mut critters: Vec<Critter> = Vec::new();
        let count = count.min(MAX_CRITTERS) as usize;
        for attempt in 0..count as u64 * 60 {
            if critters.len() == count || floor.is_empty() {
                break;
            }
            let pos = floor[rng.range(0, floor.len() as i32 - 1) as usize];
            let crowded = critters.iter().any(|other| {
                let tile = other.tile();
                pos.x.abs_diff(tile.x).max(pos.y.abs_diff(tile.y)) < SPACING
            });
            if !crowded {
                critters.push(Critter::at(pos, mix(seed ^ mix(attempt + 1))));
            }
        }
        Self { critters, remains: Vec::new() }
    }

    pub fn critters(&self) -> &[Critter] {
        &self.critters
    }

    /// Hands over what those killed since last time have left where they fell,
    /// to be laid on the [Ground](crate::ground::Ground).
    pub fn take_remains(&mut self) -> Vec<Pile> {
        std::mem::take(&mut self.remains)
    }

    pub fn add(&mut self, critter: Critter) {
        self.critters.push(critter);
    }

    /// Moves critter number `index` to the middle of `pos`. False if there is no
    /// such critter or the tile cannot be stood on.
    pub fn place(&mut self, map: &Map, index: usize, pos: TilePos) -> bool {
        match self.critters.get_mut(index) {
            Some(critter) if map.is_passable(pos) => {
                critter.body = Body::sized(pos, CRITTER_RADIUS);
                true
            }
            _ => false,
        }
    }

    /// Gets critters out of anything they have ended up in. Those with nowhere
    /// to go are gone.
    pub fn get_clear(&mut self, map: &Map) {
        self.critters.retain_mut(|critter| critter.body.get_clear(map));
    }

    /// Lets every critter act for a short while.
    pub(crate) fn act(&mut self, map: &Map, player: &Player, seconds: f32) {
        let danger = player.is_alive().then(|| player.position());
        for critter in &mut self.critters {
            critter.act(map, danger, seconds);
        }
    }

    /// Eases critters apart from each other and from the player.
    pub(crate) fn make_way(&mut self, map: &Map, player: &mut Player) {
        for index in 0..self.critters.len() {
            let (earlier, rest) = self.critters.split_at_mut(index);
            let critter = &mut rest[0];
            for other in earlier {
                ease_apart(map, &mut critter.body, &mut other.body, 0.5, false);
            }
        }
        // The player last, so that none is left inside them.
        if player.is_alive() {
            let share = give_way(player.strength(), CRITTER_STRENGTH);
            for critter in &mut self.critters {
                ease_apart(map, &mut player.body, &mut critter.body, share, true);
            }
        }
    }

    /// Moves whichever critters overlap `unmoved` out of it.
    pub(crate) fn keep_off(&mut self, map: &Map, mut unmoved: Body) {
        for critter in &mut self.critters {
            ease_apart(map, &mut critter.body, &mut unmoved, 1.0, false);
        }
    }

    /// Eases critters apart from somebody else of the given strength, who is
    /// not held up by one with nowhere to go. One caught between them and the
    /// player slips out sideways.
    pub(crate) fn give_way_to(
        &mut self,
        map: &Map,
        other: &mut Body,
        strength: u32,
        player: &Player,
    ) {
        let share = give_way(strength, CRITTER_STRENGTH);
        for critter in &mut self.critters {
            let body = &mut critter.body;
            let caught = player.is_alive()
                && body.depth(other) > 0.0
                && distance((body.x, body.y), player.position())
                    < body.radius + PLAYER_RADIUS + SLIP;
            if caught {
                // Further to whichever side of the line between them it is on.
                let (px, py) = player.position();
                let (dx, dy) = (other.x - px, other.y - py);
                let length = dx.hypot(dy);
                if length > 0.0 {
                    let side = (dx * (body.y - py) - dy * (body.x - px)).signum();
                    let step = side * SLIP / length;
                    body.shift(map, -dy * step, dx * step);
                }
            }
            ease_apart(map, other, body, share, false);
        }
    }

    /// The nearest critter that the player could hit from where they are.
    pub(crate) fn target(&self, map: &Map, player: &Player) -> Option<usize> {
        self.critters
            .iter()
            .enumerate()
            .filter(|(_, critter)| player.fighter.reaches(map, &player.body, &critter.body))
            .map(|(index, critter)| (distance(critter.position(), player.position()), index))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, index)| index)
    }

    /// Lands the player's blow on critter number `index`.
    pub(crate) fn strike(&mut self, index: usize, player: &mut Player) -> Blow {
        // What this blow does, before any level it earns adds to the next.
        let damage = player.stats().attack;
        let critter = &mut self.critters[index];
        let fatal = player.fighter.strike(&mut critter.fighter);
        let at = critter.position();
        let mut experience = 0;
        if fatal {
            self.critters.remove(index);
            self.remains.push(Pile::new(&RAW_MEAT, 1, at));
            experience = CRITTER_EXPERIENCE;
            player.gain_experience(experience);
        } else {
            critter.startle();
        }
        Blow { target: Target::Critter, at, damage, fatal, experience }
    }
}

/// One of the [COURSES] directions.
fn course(n: u32) -> (f32, f32) {
    let angle = n as f32 / COURSES as f32 * TAU;
    (angle.cos(), angle.sin())
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn is_water(map: &Map, pos: TilePos) -> bool {
    map.cover(pos).is_some_and(Cover::is_water)
}
