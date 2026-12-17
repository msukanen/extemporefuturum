//! The player, walking a [Map].
//!
//! Like the map, this is plain Rust with no Godot types. Positions are in
//! tiles, and a tile `x`, `y` is the unit square centred on those coordinates.

use crate::search::Search;
use crate::body::{BODY_RADIUS, Body, tile_at};
use crate::combat::{Fighter, Stats};
use crate::equipment::{Digger, Equipment};
use crate::experience::Experience;
use crate::hoard::{Hoards, Unearthing};
use crate::inventory::{Inventory, Stack};
use crate::item::{Fitting, ItemKind, PLANK, RAW_FISH, Slot};
use crate::map::{Cover, Dig, Map, TilePos, Way};
use crate::stamina::{
    self, BLOW_COST, BLOW_PAUSE, STAMINA_PER_LEVEL, Stamina, WEAKEST_BLOW, WINDED_SHARE,
};
use crate::strength;
use crate::swimming::{self, DROWNING, Swimming};

/// Radius of the player's body.
pub const PLAYER_RADIUS: f32 = BODY_RADIUS;
/// Tiles covered per second on dry floor.
pub const WALK_SPEED: f32 = 5.0;
/// How far from the middle of the body digging reaches.
pub const DIG_REACH: f32 = 1.0;
/// The strength a player starts with.
pub const PLAYER_STRENGTH: u32 = 10;
/// Grams anyone can carry, on top of what their strength adds.
pub const CARRY_BASE: u32 = 5_000;
/// Grams each point of strength adds to what can be carried.
pub const CARRY_PER_STRENGTH: u32 = 1_000;
/// What a player starts a fight with, bare-handed.
pub const PLAYER_STATS: Stats =
    Stats { hit_points: 100, attack: 8, attack_speed: 1.5, melee_range: 0.4 };
/// Hit points each level climbed adds.
pub const HIT_POINTS_PER_LEVEL: u32 = 10;
/// Attack each level climbed adds.
pub const ATTACK_PER_LEVEL: u32 = 1;
/// Share of their most hit points, in percent, a fall into a chasm costs.
pub const FALL_DAMAGE_PERCENT: u32 = 35;
/// How far from the edge of the body deep water may be for fishing in it.
pub const FISHING_REACH: f32 = 1.0;
/// How long one may push at a chasm's edge, teetering, before going over.
pub const TEETER_SECONDS: f32 = 0.6;
/// How long one must lean on the wall of a secret room for it to give way.
pub const LEAN_SECONDS: f32 = 1.2;
/// How close to a hidden door a passing player may notice it.
pub const NOTICE_REACH: f32 = 1.5;
/// How far around them a search takes in.
pub const SEARCH_REACH: f32 = 2.5;
/// How long a search takes, and the stamina it costs.
pub const SEARCH_SECONDS: f32 = 2.0;
pub const SEARCH_STAMINA: f32 = 15.0;
/// How close to a chasm the body must come, beyond touching, to go over the
/// edge when walking at it.
const EDGE: f32 = 0.05;

/// What came of laying a plank on a chasm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Laid {
    /// It went down, and this many more make a bridge of the tile.
    Plank { left: u32 },
    /// That was the last one: the tile is a bridge now.
    Bridged,
    /// They have no planks.
    NoPlanks,
    /// Still getting their arms back from the last bout of work.
    Resting,
    /// The tile is beyond their reach.
    Far,
    /// There is no chasm there.
    Nothing,
    /// The dead build nothing.
    Dead,
}

/// Where walking leaves somebody with regard to the edge of a chasm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Edge {
    /// Not walking into one.
    Safe,
    /// Pushing at the edge; this many seconds more and they go over.
    Teetering { left: f32 },
    /// Over the edge: they fall.
    Over,
}

/// How a search is coming along.
#[derive(Debug, Clone, PartialEq)]
pub enum Searching {
    /// Not searching, or no longer: moving or fighting breaks it off.
    Not,
    /// This many percent done.
    Busy(u32),
    /// Done, with these secret rooms found, if any (see [Map::secrets]).
    Done(Vec<usize>),
}

/// What came of a spell of fishing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fished {
    /// Something bit, and is in the pack, or was let go for want of room.
    Caught { kind: &'static ItemKind, kept: bool },
    /// The line is in the water; this much of the wait for a bite is over,
    /// in percent.
    Waiting(u32),
    /// Not fishing: no rod, no deep water near, on the move, or dead.
    Not,
}

/// What came of trying to use an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Used {
    /// Food, one of which is now gone.
    Ate { kind: &'static ItemKind, healed: u32 },
    /// Food, kept for when it is of some good.
    NotHurt,
    /// Equipment, now in use. Whatever it replaced is back among the rest.
    Equipped { kind: &'static ItemKind, replaced: Option<&'static ItemKind> },
    /// A map to something buried, which is read by whoever has the say over
    /// what is buried, and used up then if there was anything to show. It is
    /// still in the pack until then.
    Chart { kind: &'static ItemKind },
    /// Nothing is to be done with it.
    Useless,
}

/// What came of digging at a tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dug {
    /// A bout of digging, and what is left of the rubble.
    Bout(Dig),
    /// Still getting their breath, or rather their arms back, from the last bout.
    Resting,
    /// The tile is beyond their reach.
    Far,
    /// Digging at ground rather than rubble, and what came of it.
    Ground(Unearthing),
    /// There is no rubble there, or nothing to dig at all.
    Nothing,
    /// The dead dig no more.
    Dead,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Player {
    pub(crate) body: Body,
    pub(crate) fighter: Fighter,
    strength: u32,
    inventory: Inventory,
    experience: Experience,
    /// Money, which weighs nothing.
    coins: u32,
    equipment: Equipment,
    stamina: Stamina,
    swimming: Swimming,
    /// Drowning that has not yet come to a whole hit point.
    strain: f32,
    /// Seconds until the next bout of digging; ready at zero or below.
    dig_wait: f32,
    /// Seconds spent fishing since the last catch.
    #[serde(default)]
    fishing: f32,
    /// Seconds spent pushing at a chasm's edge without a break.
    #[serde(skip)]
    teetering: f32,
    /// How good they are at finding hidden things.
    #[serde(default)]
    search: Search,
    /// Seconds spent leaning on a hidden door without a break.
    #[serde(skip)]
    leaning: f32,
    /// Seconds spent on the search under way, if there is one.
    #[serde(skip)]
    searching: Option<f32>,
    /// Whether they stand on stairs already, which are then not taken again
    /// until they have stepped off.
    #[serde(default)]
    on_stairs: bool,
}

impl Player {
    /// A player standing in the middle of `pos`.
    pub const fn at(pos: TilePos) -> Self {
        Self {
            body: Body::at(pos),
            fighter: Fighter::new(PLAYER_STATS),
            strength: PLAYER_STRENGTH,
            inventory: Inventory::new(),
            experience: Experience::new(),
            coins: 0,
            equipment: Equipment::new(),
            stamina: Stamina::new(),
            swimming: Swimming::new(),
            strain: 0.0,
            dig_wait: 0.0,
            fishing: 0.0,
            teetering: 0.0,
            search: Search::new(),
            leaning: 0.0,
            searching: None,
            on_stairs: false,
        }
    }

    pub fn stats(&self) -> Stats {
        self.fighter.stats()
    }

    /// Changes what they fight with, leaving them unhurt. Levels climbed after
    /// this add to it.
    pub fn set_stats(&mut self, stats: Stats) {
        self.fighter = Fighter::new(stats);
        self.fighter.equip(self.equipment.gear());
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

    /// What they have learned the hard way.
    pub const fn experience(&self) -> Experience {
        self.experience
    }

    pub const fn level(&self) -> u32 {
        self.experience.level()
    }

    /// Adds experience, growing tougher by [HIT_POINTS_PER_LEVEL] and
    /// [ATTACK_PER_LEVEL] for each level that climbs, and returns how many did.
    /// The dead learn nothing.
    pub fn gain_experience(&mut self, points: u32) -> u32 {
        if !self.is_alive() {
            return 0;
        }
        let levels = self.experience.gain(points);
        self.stamina.grow(levels * STAMINA_PER_LEVEL);
        self.fighter.toughen(levels * HIT_POINTS_PER_LEVEL, levels * ATTACK_PER_LEVEL);
        for _ in 0..levels {
            self.search.rank_up();
        }
        levels
    }

    /// How good they are at finding hidden things.
    pub const fn search(&self) -> Search {
        self.search
    }

    /// A rank of searching learned from a lucky find. Returns the percent
    /// gained; the dead learn nothing.
    pub fn learn_search(&mut self) -> f32 {
        if !self.is_alive() {
            return 0.0;
        }
        self.search.rank_up()
    }

    /// Lets `seconds` of walking towards `dx`, `dy` go by with regard to hidden
    /// doors: leaning on one for [LEAN_SECONDS] finds it, whatever one's skill.
    /// Returns which secret room that was.
    pub fn lean(&mut self, map: &Map, dx: f32, dy: f32, seconds: f32) -> Option<usize> {
        let length = dx.hypot(dy);
        let ahead = self.body.radius + EDGE;
        let (x, y) = self.position();
        let door = (self.is_alive() && length.is_finite() && length > 0.0 && seconds.is_finite())
            .then(|| tile_at(x + dx / length * ahead, y + dy / length * ahead))
            .filter(|&pos| self.body.distance_to(pos) <= ahead)
            .and_then(|pos| map.secret_behind(pos));
        if door.is_none() {
            self.leaning = 0.0;
            return None;
        }
        self.leaning += seconds.max(0.0);
        if self.leaning < LEAN_SECONDS {
            return None;
        }
        self.leaning = 0.0;
        door
    }

    /// The hidden secret rooms with a door within `reach`.
    pub fn secrets_within<'a>(&'a self, map: &'a Map, reach: f32) -> impl Iterator<Item = usize> + 'a {
        map.secrets()
            .iter()
            .enumerate()
            .filter(move |(_, secret)| {
                !secret.is_found()
                    && secret.door().iter().any(|&pos| self.body.distance_to(pos) <= reach)
            })
            .map(|(index, _)| index)
    }

    /// A hidden room they notice in passing, if any.
    pub fn notice_secret(&self, map: &Map) -> Option<usize> {
        if !self.is_alive() {
            return None;
        }
        self.secrets_within(map, NOTICE_REACH)
            .find(|&index| self.search.notices(map.secrets()[index].difficulty()))
    }

    /// Starts searching the walls around, spending stamina on it. Returns false
    /// if they are dead, too tired, or searching already.
    pub fn begin_search(&mut self) -> bool {
        if !self.is_alive() || self.searching.is_some() || self.stamina.current() < SEARCH_STAMINA {
            return false;
        }
        self.stamina.spend(SEARCH_STAMINA);
        self.searching = Some(0.0);
        true
    }

    /// Lets `seconds` of the search under way go by. Anything but staying
    /// `still` breaks it off.
    pub fn search_on(&mut self, map: &Map, still: bool, seconds: f32) -> Searching {
        let Some(spent) = self.searching else {
            return Searching::Not;
        };
        if !still || !self.is_alive() || !seconds.is_finite() {
            self.searching = None;
            return Searching::Not;
        }
        let spent = spent + seconds.max(0.0);
        if spent < SEARCH_SECONDS {
            self.searching = Some(spent);
            return Searching::Busy((spent / SEARCH_SECONDS * 100.0) as u32);
        }
        self.searching = None;
        let found = self
            .secrets_within(map, SEARCH_REACH)
            .filter(|&index| self.search.finds(map.secrets()[index].difficulty()))
            .collect();
        Searching::Done(found)
    }

    /// The money they have.
    pub const fn coins(&self) -> u32 {
        self.coins
    }

    pub fn earn(&mut self, coins: u32) {
        self.coins = self.coins.saturating_add(coins);
    }

    /// Parts with `coins`, if they have that many. False if not.
    pub fn pay(&mut self, coins: u32) -> bool {
        let left = self.coins.checked_sub(coins);
        left.inspect(|&left| self.coins = left).is_some()
    }

    /// What they are carrying.
    pub const fn inventory(&self) -> &Inventory {
        &self.inventory
    }

    /// What they have equipped.
    pub const fn equipment(&self) -> &Equipment {
        &self.equipment
    }

    /// Everything they carry, equipped or not, in grams.
    pub fn load(&self) -> u32 {
        self.inventory.grams().saturating_add(self.equipment.grams())
    }

    /// Grams they can carry, which goes by strength. One grown weaker keeps what
    /// they have, but can take no more until under this.
    pub const fn capacity(&self) -> u32 {
        CARRY_BASE + CARRY_PER_STRENGTH * self.strength
    }

    /// Takes up as many of `count` items as they can still carry, and returns
    /// how many that was. The dead take nothing.
    pub fn pick_up(&mut self, kind: &'static ItemKind, count: u32) -> u32 {
        if !self.is_alive() {
            return 0;
        }
        let room = self.capacity().saturating_sub(self.load());
        self.inventory.add(kind, count, room)
    }

    /// Takes the equipment from stack number `index` into use, in the place it
    /// belongs, and puts back what was there. Returns what that was, or `None`
    /// if it cannot be equipped, there is no such stack, or they are dead.
    pub fn equip(&mut self, index: usize) -> Option<Used> {
        let kind = self.inventory.stacks().get(index)?.kind();
        kind.fitting()?;
        if !self.is_alive() {
            return None;
        }
        self.inventory.remove(index, 1);
        let replaced = self.equipment.put(kind).ok()?;
        if let Some(old) = replaced {
            // What they already carried needs no room that they did not have.
            self.inventory.add(old, 1, u32::MAX);
        }
        self.fighter.equip(self.equipment.gear());
        Some(Used::Equipped { kind, replaced })
    }

    /// Whether `kind` would do its job better than what they have equipped for
    /// it, or than going without. What cannot be equipped never does.
    pub fn is_upgrade(&self, kind: &ItemKind) -> bool {
        kind.fitting().is_some_and(|fitting| fitting.worth() > self.equipment.worth_in(fitting.slot()))
    }

    /// The number of the stack holding the best of what they carry that fits
    /// `slot`, if any does.
    pub fn best_for(&self, slot: Slot) -> Option<usize> {
        let stacks = self.inventory.stacks();
        let mut best: Option<(usize, f32)> = None;
        for (index, stack) in stacks.iter().enumerate() {
            let Some(fitting) = stack.kind().fitting().filter(|f| f.slot() == slot) else {
                continue;
            };
            let worth = fitting.worth();
            if best.is_none_or(|(_, top)| worth > top) {
                best = Some((index, worth));
            }
        }
        best.map(|(index, _)| index)
    }

    /// Takes what is in `slot` off and puts it with the rest of what they carry.
    /// Returns it, or `None` if there was nothing there or they are dead.
    pub fn unequip(&mut self, slot: Slot) -> Option<&'static ItemKind> {
        if !self.is_alive() {
            return None;
        }
        let kind = self.equipment.take(slot)?;
        self.inventory.add(kind, 1, u32::MAX);
        self.fighter.equip(self.equipment.gear());
        Some(kind)
    }

    /// What they dig with.
    pub fn digger(&self) -> Digger {
        self.equipment.digger()
    }

    /// Whether another bout of digging may begin.
    pub fn can_dig(&self) -> bool {
        self.dig_wait <= 0.0001
    }

    /// Lets time pass towards being able to dig again. Time spent with nothing
    /// to dig is not saved up.
    pub fn rest(&mut self, seconds: f32) {
        if self.dig_wait > 0.0001 {
            self.dig_wait = (self.dig_wait - seconds).max(-seconds);
        } else {
            self.dig_wait = 0.0;
        }
    }

    /// Digs at the rubble on `pos`, with what they have to dig with, if it is
    /// within reach and they are rested. A bout takes [Digger::interval] to
    /// recover from, however it went.
    pub fn dig(&mut self, map: &mut Map, pos: TilePos) -> Dug {
        if !self.is_alive() {
            return Dug::Dead;
        }
        if map.rubble(pos).is_none() {
            return Dug::Nothing;
        }
        if !self.can_reach(pos) {
            return Dug::Far;
        }
        if !self.can_dig() {
            return Dug::Resting;
        }
        let digger = self.digger();
        // A bout that came late makes up for it in the next.
        self.dig_wait += digger.interval;
        map.dig(pos, digger.effort).map_or(Dug::Nothing, Dug::Bout)
    }

    /// Lays a plank from the pack on the chasm at `pos`, at the pace and reach
    /// of digging. Enough planks make the tile a bridge.
    pub fn lay_plank(&mut self, map: &mut Map, pos: TilePos) -> Laid {
        if !self.is_alive() {
            return Laid::Dead;
        }
        if !map.is_chasm(pos) {
            return Laid::Nothing;
        }
        if !self.can_reach(pos) {
            return Laid::Far;
        }
        let Some(index) = self.inventory.stacks().iter().position(|s| s.kind() == &PLANK) else {
            return Laid::NoPlanks;
        };
        if !self.can_dig() {
            return Laid::Resting;
        }
        self.dig_wait += self.digger().interval;
        self.inventory.remove(index, 1);
        match map.lay_plank(pos) {
            Some(0) => Laid::Bridged,
            Some(left) => Laid::Plank { left },
            None => Laid::Nothing,
        }
    }

    /// Whether walking towards `dx`, `dy` from where they stand takes them
    /// over the edge of a chasm: they are at the edge, and the way leads in.
    pub fn steps_into_chasm(&self, map: &Map, dx: f32, dy: f32) -> bool {
        let length = dx.hypot(dy);
        if !self.is_alive() || !length.is_finite() || length == 0.0 {
            return false;
        }
        let (x, y) = self.position();
        let ahead = self.body.radius + EDGE;
        let pos = tile_at(x + dx / length * ahead, y + dy / length * ahead);
        map.is_chasm(pos) && self.body.distance_to(pos) <= ahead
    }

    /// Lets `seconds` of walking towards `dx`, `dy` go by with regard to the
    /// edge of a chasm: walking into one has them teeter at the edge, and
    /// only after [TEETER_SECONDS] of it do they go over. Walking any other way,
    /// or not at all, steadies them at once.
    pub fn press_at_edge(&mut self, map: &Map, dx: f32, dy: f32, seconds: f32) -> Edge {
        if !self.steps_into_chasm(map, dx, dy) || !seconds.is_finite() {
            self.teetering = 0.0;
            return Edge::Safe;
        }
        self.teetering += seconds.max(0.0);
        if self.teetering >= TEETER_SECONDS {
            self.teetering = 0.0;
            Edge::Over
        } else {
            Edge::Teetering { left: TEETER_SECONDS - self.teetering }
        }
    }

    /// Takes the harm of a fall into a chasm, and returns how much that was.
    /// Where they land is for whoever has the say over the map.
    pub fn fall(&mut self) -> u32 {
        if !self.is_alive() {
            return 0;
        }
        let most = self.fighter.stats().hit_points;
        let damage = (most * FALL_DAMAGE_PERCENT).div_ceil(100).max(1);
        let before = self.hit_points();
        self.hurt(damage);
        self.fishing = 0.0;
        self.teetering = 0.0;
        before - self.hit_points()
    }

    /// Lets `seconds` of fishing go by, if they are `still` with a rod in hand
    /// and deep water within [FISHING_REACH]. Moving, or anything else, starts
    /// the wait for a bite over.
    pub fn fish(&mut self, map: &Map, still: bool, seconds: f32) -> Fished {
        let rod = self.equipment.worn(Slot::Tool).and_then(ItemKind::fitting);
        let interval = match rod {
            Some(Fitting::Rod { interval }) => interval,
            _ => 0.0,
        };
        let tile = self.tile();
        let by_water = (-2..=2).any(|dy| {
            (-2..=2).any(|dx| {
                let pos = tile.offset(dx, dy);
                map.cover(pos) == Some(Cover::Deep) && self.body.distance_to(pos) <= FISHING_REACH
            })
        });
        let fishing = self.is_alive()
            && still
            && interval > 0.0
            && by_water
            && seconds.is_finite()
            && map.cover(tile) != Some(Cover::Deep);
        if !fishing {
            self.fishing = 0.0;
            return Fished::Not;
        }
        self.fishing += seconds.max(0.0);
        if self.fishing < interval {
            return Fished::Waiting((self.fishing / interval * 100.0) as u32);
        }
        self.fishing = 0.0;
        let kept = self.pick_up(&RAW_FISH, 1) == 1;
        Fished::Caught { kind: &RAW_FISH, kept }
    }

    /// Digs at the ground on `pos`, where it is clear floor, in the hope of what
    /// may be buried (see [Hoards]). Reach, rest and the pace of digging are as
    /// for rubble. Ground already dug is not dug again, and costs no bout.
    pub fn dig_ground(&mut self, map: &Map, hoards: &mut Hoards, pos: TilePos) -> Dug {
        if !self.is_alive() {
            return Dug::Dead;
        }
        let clear = map.is_passable(pos)
            && map.rubble(pos).is_none()
            && map.cover(pos).is_none()
            && !map.has_prop(pos);
        if !clear || hoards.is_searched(pos) {
            return Dug::Nothing;
        }
        if !self.can_reach(pos) {
            return Dug::Far;
        }
        if !self.can_dig() {
            return Dug::Resting;
        }
        let digger = self.digger();
        self.dig_wait += digger.interval;
        Dug::Ground(hoards.dig(pos, digger.effort))
    }

    /// Takes up to `count` items out of stack number `index`, for putting down
    /// (see [Ground::drop_from](crate::ground::Ground::drop_from)) or doing away
    /// with. The dead hold on to everything.
    pub fn remove_items(&mut self, index: usize, count: u32) -> Option<Stack> {
        if !self.is_alive() {
            return None;
        }
        self.inventory.remove(index, count)
    }

    /// Puts an item from stack number `index` to its use: food gets eaten, if
    /// they are hurt. `None` if there is no such stack, or they are dead.
    pub fn use_item(&mut self, index: usize) -> Option<Used> {
        let kind = self.inventory.stacks().get(index)?.kind();
        if !self.is_alive() {
            return None;
        }
        if kind.fitting().is_some() {
            return self.equip(index);
        }
        if kind.is_chart() {
            return Some(Used::Chart { kind });
        }
        Some(if kind.heals() == 0 {
            Used::Useless
        } else if self.hit_points() >= self.stats().hit_points {
            Used::NotHurt
        } else {
            self.inventory.remove(index, 1);
            let healed = self.heal(kind.heals());
            Used::Ate { kind, healed }
        })
    }

    /// Puts them in the middle of `pos`, as they are.
    pub fn move_to(&mut self, pos: TilePos) {
        self.body = Body::at(pos);
    }

    /// Puts them at `pos` on a level they have just come to, with nothing of
    /// what they were about on the last one.
    pub fn arrive(&mut self, map: &Map, pos: TilePos) {
        self.move_to(pos);
        self.settle(map);
        self.fishing = 0.0;
        self.teetering = 0.0;
        self.leaning = 0.0;
        self.searching = None;
    }

    /// Notes whether where they stand has stairs, which are not taken from
    /// there.
    pub fn settle(&mut self, map: &Map) {
        self.on_stairs = map.stair_at(self.tile()).is_some();
    }

    /// The way the stairs lead that they have just stepped onto, if they have.
    pub fn step_on_stairs(&mut self, map: &Map) -> Option<Way> {
        let under = map.stair_at(self.tile());
        let was = std::mem::replace(&mut self.on_stairs, under.is_some());
        under.filter(|_| !was && self.is_alive())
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

    /// The share of [WALK_SPEED] the ground underfoot allows them, as the
    /// swimmer and the tired they are.
    pub fn pace(&self, map: &Map) -> f32 {
        swimming::pace(map.cover(self.tile()), self.swimming.level(), self.is_exhausted())
    }

    /// What they have left to swim and the like with.
    pub const fn stamina(&self) -> f32 {
        self.stamina.current()
    }

    /// The most stamina they can have, which grows with the level.
    pub const fn stamina_capacity(&self) -> u32 {
        stamina::capacity(self.level())
    }

    /// Whether stamina is low enough for their blows to be weaker for it, short
    /// of being exhausted, which stops them altogether.
    pub fn is_winded(&self) -> bool {
        !self.is_exhausted() && self.blow_power() < 1.0
    }

    /// What share of its damage a blow of theirs does just now: the whole of
    /// it while they have plenty of stamina, then less the less they have.
    pub fn blow_power(&self) -> f32 {
        let winded_at = self.stamina_capacity() as f32 * WINDED_SHARE;
        let left = (self.stamina.current() / winded_at.max(1.0)).clamp(0.0, 1.0);
        WEAKEST_BLOW + (1.0 - WEAKEST_BLOW) * left
    }

    /// Whether they have the strength to strike at all.
    pub fn can_strike(&self) -> bool {
        self.is_alive() && !self.is_exhausted()
    }

    /// Strikes `other` with what they have in them, which wears on them and
    /// holds off their getting their breath back for a moment. Returns the
    /// damage done, before armor, and whether it killed.
    pub(crate) fn strike(&mut self, other: &mut Fighter) -> (u32, bool) {
        let attack = self.stats().attack;
        let damage = match attack {
            0 => 0,
            _ => ((attack as f32 * self.blow_power()).round() as u32).max(1),
        };
        self.stamina.spend(BLOW_COST);
        self.stamina.pause_for(BLOW_PAUSE);
        (damage, self.fighter.strike_for(other, damage))
    }

    /// Whether they ran out of stamina and have not got enough back. Everything
    /// takes them longer meanwhile.
    pub const fn is_exhausted(&self) -> bool {
        self.stamina.is_exhausted()
    }

    /// Gives them all their stamina back at once.
    pub fn catch_breath(&mut self) {
        self.stamina.refill(self.stamina_capacity());
        self.strain = 0.0;
    }

    /// How well they swim, from 0 to [MAX_SWIMMING](swimming::MAX_SWIMMING).
    pub fn swimming(&self) -> u32 {
        self.swimming.level()
    }

    /// Seconds of practice towards the next level of swimming, and how many that
    /// takes. `None` for the best there is.
    pub fn swimming_progress(&self) -> Option<(f32, f32)> {
        self.swimming.progress()
    }

    /// Makes them swim as well as `level` (at most the best there is), with no
    /// practice towards the next.
    pub fn set_swimming(&mut self, level: u32) {
        self.swimming = Swimming::of_level(level);
    }

    /// Lets `seconds` pass with them on `cover`: swimming and wading wear them
    /// out and teach them something, as less so the better they swim; out of the
    /// water they get their breath back. Those exhausted in deep water drown, a
    /// little at a time. Returns how many levels of swimming they gained.
    fn tire(&mut self, cover: Option<Cover>, seconds: f32) -> u32 {
        if !seconds.is_finite() || seconds <= 0.0 {
            return 0;
        }
        let capacity = self.stamina_capacity();
        self.stamina.fit_to(capacity);
        let Some(water) = cover.filter(|cover| cover.is_water()) else {
            self.stamina.regain(seconds, capacity);
            self.strain = 0.0;
            return 0;
        };
        let level = self.swimming.level();
        self.stamina.spend(swimming::drain(Some(water), level) * seconds);
        let deep = water == Cover::Deep;
        let practice = if deep { seconds } else { seconds * swimming::WADING_PRACTICE };
        let gained = self.swimming.practise(practice);
        if deep && self.stamina.is_exhausted() {
            self.strain += DROWNING * seconds;
            let whole = self.strain.floor();
            self.strain -= whole;
            self.fighter.wound(whole as u32);
        } else {
            self.strain = 0.0;
        }
        gained
    }

    /// Walks for `seconds` towards `dx`, `dy`, sliding along whatever is in the
    /// way. A direction longer than 1 is shortened to 1, so that diagonals are
    /// no faster; a shorter one walks slower.
    ///
    /// Whatever the player stands in wears on them (see [Player::tire]), and
    /// standing still in deep water as much as swimming. Returns how many levels
    /// of swimming they gained.
    pub fn walk(&mut self, map: &Map, dx: f32, dy: f32, seconds: f32) -> u32 {
        if !self.is_alive() {
            return 0;
        }
        let gained = self.tire(map.cover(self.tile()), seconds);
        let (level, exhausted) = (self.swimming.level(), self.is_exhausted());
        let pace = |cover| swimming::pace(cover, level, exhausted);
        self.body.walk_with(map, dx, dy, WALK_SPEED, seconds, pace);
        gained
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
