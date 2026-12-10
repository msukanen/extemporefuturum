//! Placeholder enemies: they wander about until the player comes near, then give
//! chase, and strike whenever they have the player in range.
//!
//! Bodies are solid. Who gives way when two press together goes by their
//! strengths (see [give_way]), and one that cannot be budged stops whoever
//! pushes at it. Critters (see [Flock]) are moved and struck here too, sharing
//! the floor and the player's blows.
//!
//! Like the map, this is plain Rust with no Godot types.

use std::collections::{HashMap, VecDeque};

use crate::body::{BODY_RADIUS, Body, ease_apart};
use crate::combat::{Blow, Fighter, Stats, Target, clear_between};
use crate::critter::Flock;
use crate::map::{Map, Tile, TilePos};
use crate::player::Player;
use crate::rng::{Rng, mix};
use crate::strength::{self, give_way};
use crate::trade::Trader;

/// Radius of an enemy's body.
pub const ENEMY_RADIUS: f32 = BODY_RADIUS;
/// Tiles covered per second on dry floor when giving chase, slower than the
/// player so that it is possible to get away.
pub const CHASE_SPEED: f32 = 3.2;
/// Likewise when wandering.
pub const WANDER_SPEED: f32 = 1.2;
/// An enemy takes notice once the player is this few steps away by foot, which
/// does not require seeing them.
pub const NOTICE_STEPS: u32 = 10;
/// Having noticed, it follows until the player is more steps away than this.
pub const LOSE_STEPS: u32 = 18;
/// How close to the player, middle to middle, an enemy comes at the closest.
/// Those with a long reach stop further off.
pub const CONTACT: f32 = 0.85;
/// Most enemies one request can place.
pub const MAX_ENEMIES: u32 = 64;
/// The strength of an enemy unless given another.
pub const ORDINARY_STRENGTH: u32 = 10;

/// Free tiles wanted between enemies when they are placed.
const SPACING: u32 = 3;
/// Longest time moved through at once.
const SLICE: f32 = 0.05;
/// Longest time made up for after a hitch.
const MOST: f32 = 0.25;
/// Rounds of easing apart overlapping bodies after each slice. One alone leaves
/// those queueing for the same spot well inside each other.
const EASINGS: u32 = 4;
/// How long the way to a player standing still is relied on before it is worked
/// out again, in case something has fallen or been dug since.
const TRAIL_LASTS: f32 = 0.25;
/// How far into one that cannot be budged the player may squeeze.
const SQUEEZE: f32 = 0.02;
/// How far inside its range an enemy likes to have the player.
const HOLD_BACK: f32 = 0.25;
/// Gives strengths their own run of luck, apart from what an enemy does.
const STRENGTH_STREAM: u64 = 0x5354_5245_4e47_0001;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Mood {
    Wandering,
    Chasing,
}

/// How big an enemy is, which says much about how it fights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Build {
    /// Frail and short in the reach, but quick.
    Small,
    Medium,
    /// Hard to kill and hits hard from far off, but slowly.
    Large,
}

impl Build {
    /// What an enemy of this size fights with.
    pub const fn stats(self) -> Stats {
        let (hit_points, attack, attack_speed, melee_range) = match self {
            Self::Small => (12, 2, 1.6, 0.25),
            Self::Medium => (30, 5, 1.0, 0.4),
            Self::Large => (90, 15, 0.6, 0.85),
        };
        Stats { hit_points, attack, attack_speed, melee_range }
    }

    /// Experience there is in killing one of this size.
    pub const fn experience(self) -> u32 {
        match self {
            Self::Small => 5,
            Self::Medium => 15,
            Self::Large => 60,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Enemy {
    body: Body,
    fighter: Fighter,
    build: Build,
    strength: u32,
    mood: Mood,
    rng: Rng,
    /// Direction of the current bout of wandering; zero while standing about.
    heading: (f32, f32),
    /// Seconds left of that bout.
    bout: f32,
}

impl Enemy {
    /// A medium-sized enemy standing in the middle of `pos`, with its own run of
    /// luck.
    pub fn at(pos: TilePos, seed: u64) -> Self {
        Self {
            body: Body::at(pos),
            fighter: Fighter::new(Build::Medium.stats()),
            build: Build::Medium,
            strength: ORDINARY_STRENGTH,
            mood: Mood::Wandering,
            rng: Rng::new(seed),
            heading: (0.0, 0.0),
            bout: 0.0,
        }
    }

    /// The same enemy with another strength, clamped to `1..=MAX_STRENGTH`.
    pub fn with_strength(mut self, strength: u32) -> Self {
        self.strength = strength::clamped(strength);
        self
    }

    pub const fn strength(&self) -> u32 {
        self.strength
    }

    /// The same enemy in another size, unhurt and fighting as that size does.
    pub fn with_build(mut self, build: Build) -> Self {
        self.build = build;
        self.with_stats(build.stats())
    }

    /// The same enemy fighting with something else, unhurt.
    pub fn with_stats(mut self, stats: Stats) -> Self {
        self.fighter = Fighter::new(stats);
        self
    }

    pub const fn build(&self) -> Build {
        self.build
    }

    pub fn stats(&self) -> Stats {
        self.fighter.stats()
    }

    /// What is left of it.
    pub const fn hit_points(&self) -> u32 {
        self.fighter.hit_points()
    }

    /// How far off, middle to middle, it likes to stand when it can strike from
    /// there.
    fn stand_off(&self) -> f32 {
        (2.0 * BODY_RADIUS + self.stats().melee_range - HOLD_BACK).max(CONTACT)
    }

    /// The middle of the body.
    pub const fn position(&self) -> (f32, f32) {
        (self.body.x, self.body.y)
    }

    /// The tile under the middle of the body.
    pub fn tile(&self) -> TilePos {
        self.body.tile()
    }

    pub const fn mood(&self) -> Mood {
        self.mood
    }

    /// Whether the whole body is on passable ground.
    pub fn fits(&self, map: &Map) -> bool {
        self.body.fits(map)
    }

    /// Whether any of the body is over the tile `pos`.
    pub fn overlaps(&self, pos: TilePos) -> bool {
        self.body.overlaps(pos)
    }

    /// Moves for a short while, given the player and how many steps away from
    /// them each nearby tile is.
    fn act(&mut self, map: &Map, player: &Player, trail: &HashMap<TilePos, u32>, seconds: f32) {
        let steps = trail.get(&self.tile()).copied();
        self.mood = match (self.mood, steps) {
            (_, Some(steps)) if steps <= NOTICE_STEPS => Mood::Chasing,
            (Mood::Chasing, Some(_)) => Mood::Chasing,
            _ => Mood::Wandering,
        };
        match (self.mood, steps) {
            (Mood::Chasing, Some(steps)) => self.chase(map, player, trail, steps, seconds),
            _ => self.wander(map, seconds),
        }
    }

    fn chase(
        &mut self,
        map: &Map,
        player: &Player,
        trail: &HashMap<TilePos, u32>,
        steps: u32,
        seconds: f32,
    ) {
        let (x, y) = player.position();
        let gap = (x - self.body.x).hypot(y - self.body.y);
        // Keeping its distance is no use with something in the way of a blow.
        let near = if clear_between(map, self.position(), (x, y)) {
            self.stand_off()
        } else {
            CONTACT
        };
        if gap <= near {
            return;
        }
        // Straight at the player once beside them, and no closer than that.
        let (goal_x, goal_y, room) = if steps <= 1 {
            (x, y, gap - near)
        } else {
            let here = self.tile();
            let next = neighbours(map, here)
                .filter_map(|pos| trail.get(&pos).map(|&left| (left, pos)))
                .filter(|&(left, _)| left < steps)
                .min_by(|a, b| {
                    let away = |p: TilePos| (p.x as f32 - x).hypot(p.y as f32 - y);
                    a.0.cmp(&b.0).then(away(a.1).total_cmp(&away(b.1)))
                });
            let Some((_, next)) = next else {
                return;
            };
            (next.x as f32, next.y as f32, f32::INFINITY)
        };
        let (dx, dy) = (goal_x - self.body.x, goal_y - self.body.y);
        let length = dx.hypot(dy);
        if length > 0.0 {
            let time = seconds.min(room / CHASE_SPEED);
            self.body.walk(map, dx / length, dy / length, CHASE_SPEED, time);
        }
    }

    fn wander(&mut self, map: &Map, seconds: f32) {
        self.bout -= seconds;
        if self.bout <= 0.0 {
            self.bout = self.rng.range(5, 20) as f32 / 10.0;
            self.heading = if self.rng.chance(40) {
                (0.0, 0.0)
            } else {
                (self.rng.range(-1, 1) as f32, self.rng.range(-1, 1) as f32)
            };
        }
        let (dx, dy) = self.heading;
        self.body.walk(map, dx, dy, WANDER_SPEED, seconds);
    }
}

/// All the enemies on a map.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Horde {
    enemies: Vec<Enemy>,
    /// Worked out afresh when needed, so not kept in a save.
    #[serde(skip)]
    trail: Option<Trail>,
}

/// The way to the player, as it was a moment ago.
#[derive(Debug, Clone)]
struct Trail {
    to: TilePos,
    /// How many steps from there each nearby tile is.
    steps: HashMap<TilePos, u32>,
    age: f32,
}

impl Horde {
    /// Up to `count` enemies on the dry floor of locations other than the first,
    /// kept apart from each other. Most are of middling size and about as strong
    /// as a fresh player, some small and feeble, and a few big brutes.
    pub fn spawn(map: &Map, seed: u64, count: u32) -> Self {
        let entrance = map.locations().first();
        let floor: Vec<TilePos> = map
            .tiles()
            .filter(|&(pos, tile)| {
                tile == Tile::Room
                    && map.is_passable(pos)
                    && map.cover(pos).is_none()
                    && !entrance.is_some_and(|first| first.cells().any(|cell| cell == pos))
            })
            .map(|(pos, _)| pos)
            .collect();
        let mut rng = Rng::new(seed);
        let mut enemies: Vec<Enemy> = Vec::new();
        let count = count.min(MAX_ENEMIES) as usize;
        for attempt in 0..count as u64 * 60 {
            if enemies.len() == count || floor.is_empty() {
                break;
            }
            let pos = floor[rng.range(0, floor.len() as i32 - 1) as usize];
            let crowded = enemies.iter().any(|other| {
                let tile = other.tile();
                pos.x.abs_diff(tile.x).max(pos.y.abs_diff(tile.y)) < SPACING
            });
            if !crowded {
                let own = mix(seed ^ mix(attempt + 1));
                let (build, strength) = random_kind(&mut Rng::new(mix(own ^ STRENGTH_STREAM)));
                enemies.push(Enemy::at(pos, own).with_build(build).with_strength(strength));
            }
        }
        Self { enemies, trail: None }
    }

    pub fn enemies(&self) -> &[Enemy] {
        &self.enemies
    }

    pub fn add(&mut self, enemy: Enemy) {
        self.enemies.push(enemy);
    }

    /// Moves enemy number `index` to the middle of `pos`. False if there is no
    /// such enemy or the tile cannot be stood on.
    pub fn place(&mut self, map: &Map, index: usize, pos: TilePos) -> bool {
        match self.enemies.get_mut(index) {
            Some(enemy) if map.is_passable(pos) => {
                enemy.body = Body::at(pos);
                true
            }
            _ => false,
        }
    }

    /// Changes the strength of enemy number `index`. False if there is no such
    /// enemy.
    pub fn set_strength(&mut self, index: usize, strength: u32) -> bool {
        let found = self.enemies.get_mut(index);
        found.is_some_and(|enemy| {
            enemy.strength = strength::clamped(strength);
            true
        })
    }

    /// [Horde::update_with] where there are no critters.
    pub fn update(&mut self, map: &Map, player: &mut Player, heading: (f32, f32), seconds: f32) {
        self.update_with(map, player, &mut Flock::default(), heading, seconds);
    }

    /// [Horde::update_around] with no trader about.
    pub fn update_with(
        &mut self,
        map: &Map,
        player: &mut Player,
        flock: &mut Flock,
        heading: (f32, f32),
        seconds: f32,
    ) {
        self.update_around(map, player, flock, None, heading, seconds);
    }

    /// Lets `seconds` pass, with the player walking towards `heading` (see
    /// [Player::walk]) and every enemy and critter acting. Move the player this
    /// way rather than on their own, or the others are no obstacle to them. A
    /// dead player stays where they fell, and nobody takes any further notice.
    /// A `trader` stands their ground, and everybody else goes around them.
    pub fn update_around(
        &mut self,
        map: &Map,
        player: &mut Player,
        flock: &mut Flock,
        trader: Option<&Trader>,
        heading: (f32, f32),
        seconds: f32,
    ) {
        if !seconds.is_finite() || seconds <= 0.0 {
            return;
        }
        let to = player.tile();
        let mut trail = self
            .trail
            .take()
            .filter(|trail| trail.to == to && trail.age < TRAIL_LASTS)
            .unwrap_or_else(|| Trail { to, steps: steps_from(map, to), age: 0.0 });
        if !player.is_alive() {
            trail.steps.clear();
        }
        let mut left = seconds.min(MOST);
        while left > 0.0 {
            let slice = left.min(SLICE);
            let player_was = player.body;
            let were: Vec<Body> = self.enemies.iter().map(|enemy| enemy.body).collect();
            player.walk(map, heading.0, heading.1, slice);
            for enemy in &mut self.enemies {
                enemy.act(map, player, &trail.steps, slice);
            }
            flock.act(map, player, slice);
            for _ in 0..EASINGS {
                self.jostle(map, player);
                for enemy in &mut self.enemies {
                    flock.give_way_to(map, &mut enemy.body, enemy.strength, player);
                }
                flock.make_way(map, player);
                if let Some(trader) = trader {
                    self.keep_off(map, player, flock, trader.body);
                }
            }
            self.hold_fast(player, player_was, &were);
            left -= slice;
        }
        trail.age += seconds;
        self.trail = Some(trail);
    }

    /// [Horde::fight_with] where there are no critters.
    pub fn fight(
        &mut self,
        map: &Map,
        player: &mut Player,
        attacking: bool,
        seconds: f32,
    ) -> Vec<Blow> {
        self.fight_with(map, player, &mut Flock::default(), attacking, seconds)
    }

    /// Lets `seconds` of fighting pass. Every enemy with the player in range
    /// strikes at its own pace, as does the player while `attacking`, at
    /// whichever enemy in range is nearest, or failing any the nearest critter.
    /// The dead are gone at once, and the player gains the experience for those
    /// they kill. Returns the blows that landed, in order.
    ///
    /// This moves nobody; that is for [Horde::update_with].
    pub fn fight_with(
        &mut self,
        map: &Map,
        player: &mut Player,
        flock: &mut Flock,
        attacking: bool,
        seconds: f32,
    ) -> Vec<Blow> {
        let mut blows = Vec::new();
        if !seconds.is_finite() || seconds <= 0.0 {
            return blows;
        }
        let mut left = seconds.min(MOST);
        while left > 0.0 && player.is_alive() {
            let slice = left.min(SLICE);
            player.fighter.recover(slice);
            if player.fighter.is_ready() {
                // Anything that fights back comes first.
                let blow = if !attacking {
                    None
                } else if let Some(index) = self.target(map, player) {
                    Some(self.strike(index, player))
                } else {
                    flock.target(map, player).map(|index| flock.strike(index, player))
                };
                match blow {
                    Some(blow) => blows.push(blow),
                    None => player.fighter.hold_back(),
                }
            }
            for enemy in &mut self.enemies {
                enemy.fighter.recover(slice);
                if !enemy.fighter.is_ready() {
                    continue;
                }
                if player.is_alive() && enemy.fighter.reaches(map, &enemy.body, &player.body) {
                    // What gets through armor, which is what the blow does.
                    let damage = player.fighter.taken(enemy.stats().attack);
                    let fatal = enemy.fighter.strike(&mut player.fighter);
                    blows.push(Blow {
                        target: Target::Player,
                        at: player.position(),
                        damage,
                        fatal,
                        experience: 0,
                    });
                } else {
                    enemy.fighter.hold_back();
                }
            }
            left -= slice;
        }
        blows
    }

    /// Lands the player's blow on enemy number `index`.
    fn strike(&mut self, index: usize, player: &mut Player) -> Blow {
        // What this blow does, before any level it earns adds to the next.
        let damage = player.stats().attack;
        let enemy = &mut self.enemies[index];
        let fatal = player.fighter.strike(&mut enemy.fighter);
        let at = enemy.position();
        let mut experience = 0;
        if fatal {
            experience = self.enemies.remove(index).build.experience();
            player.gain_experience(experience);
        }
        Blow { target: Target::Enemy, at, damage, fatal, experience }
    }

    /// The nearest enemy that the player could hit from where they are.
    fn target(&self, map: &Map, player: &Player) -> Option<usize> {
        let (x, y) = player.position();
        self.enemies
            .iter()
            .enumerate()
            .filter(|(_, enemy)| player.fighter.reaches(map, &player.body, &enemy.body))
            .map(|(index, enemy)| {
                let (ex, ey) = enemy.position();
                ((ex - x).hypot(ey - y), index)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, index)| index)
    }

    /// Gets enemies out of anything they have ended up in. Those with nowhere to
    /// go are gone.
    pub fn get_clear(&mut self, map: &Map) {
        self.enemies.retain_mut(|enemy| enemy.body.get_clear(map));
        self.trail = None;
    }

    /// Eases apart bodies that overlap, the weaker giving way the more.
    fn jostle(&mut self, map: &Map, player: &mut Player) {
        let strength = player.strength();
        for index in 0..self.enemies.len() {
            let (earlier, rest) = self.enemies.split_at_mut(index);
            let enemy = &mut rest[0];
            for other in earlier {
                let share = give_way(enemy.strength, other.strength);
                ease_apart(map, &mut enemy.body, &mut other.body, share, false);
            }
            if player.is_alive() {
                let share = give_way(strength, enemy.strength);
                ease_apart(map, &mut player.body, &mut enemy.body, share, true);
            }
        }
    }

    /// Moves whoever overlaps `unmoved` out of it.
    fn keep_off(&mut self, map: &Map, player: &mut Player, flock: &mut Flock, mut unmoved: Body) {
        for enemy in &mut self.enemies {
            ease_apart(map, &mut enemy.body, &mut unmoved, 1.0, false);
        }
        flock.keep_off(map, unmoved);
        if player.is_alive() {
            ease_apart(map, &mut player.body, &mut unmoved, 1.0, false);
        }
    }

    /// Where the player has got further into one they cannot budge, as happens
    /// with no room to give way, puts both back where they were.
    fn hold_fast(&mut self, player: &mut Player, player_was: Body, were: &[Body]) {
        let strength = player.strength();
        for (enemy, was) in self.enemies.iter_mut().zip(were) {
            if player.is_alive()
                && give_way(enemy.strength, strength) == 0.0
                && player.body.depth(&enemy.body) > player_was.depth(was).max(SQUEEZE)
            {
                player.body = player_was;
                enemy.body = *was;
            }
        }
    }
}

/// A size, and a strength to go with it.
fn random_kind(rng: &mut Rng) -> (Build, u32) {
    let (build, low, high) = match rng.range(0, 99) {
        0..15 => (Build::Small, 2, 3),
        15..85 => (Build::Medium, 6, 16),
        _ => (Build::Large, 30, 45),
    };
    (build, rng.range(low, high) as u32)
}

/// The passable tiles one step from `pos`. Diagonal steps are only taken where
/// there is room to cut the corner.
fn neighbours(map: &Map, pos: TilePos) -> impl Iterator<Item = TilePos> {
    (-1..=1)
        .flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
        .filter(move |&(dx, dy)| {
            (dx, dy) != (0, 0)
                && map.is_passable(pos.offset(dx, dy))
                && map.is_passable(pos.offset(dx, 0))
                && map.is_passable(pos.offset(0, dy))
        })
        .map(move |(dx, dy)| pos.offset(dx, dy))
}

/// How many steps from `start` each tile within [LOSE_STEPS] is.
fn steps_from(map: &Map, start: TilePos) -> HashMap<TilePos, u32> {
    let mut steps = HashMap::from([(start, 0)]);
    let mut queue = VecDeque::from([start]);
    while let Some(pos) = queue.pop_front() {
        let next_steps = steps[&pos] + 1;
        if next_steps > LOSE_STEPS {
            continue;
        }
        for next in neighbours(map, pos) {
            steps.entry(next).or_insert_with(|| {
                queue.push_back(next);
                next_steps
            });
        }
    }
    steps
}
