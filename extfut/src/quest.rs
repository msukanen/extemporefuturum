//! The errand that comes with each level: things to gather and hand over, or
//! something to find before the way down will open.

use serde::{Deserialize, Serialize};

use crate::map::{Map, Tile, TilePos};
use crate::player::Player;
use crate::rng::Rng;

/// The fewest and the most things to gather.
pub const GATHER_FEWEST: u32 = 3;
pub const GATHER_MOST: u32 = 5;
/// What is paid for each thing gathered, once they are all handed over.
pub const COINS_PER_GOOD: u32 = 6;
pub const EXPERIENCE_PER_GOOD: u32 = 8;
/// What finding the way to open the stairs teaches.
pub const UNBAR_EXPERIENCE: u32 = 20;
/// How close to a thing lying about one must be to take it.
pub const PICK_REACH: f32 = 0.6;
/// How close to whoever or whatever takes the things to hand them over, and
/// to a lever or the like to use it.
pub const QUEST_REACH: f32 = 1.2;
/// How far apart things lie, in tiles.
const GOODS_APART: u32 = 4;

/// What there is to gather.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Goods {
    Glowcaps,
    Ledgers,
    Shards,
    Bells,
}

impl Goods {
    const ALL: [Self; 4] = [Self::Glowcaps, Self::Ledgers, Self::Shards, Self::Bells];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Glowcaps => "glowcaps",
            Self::Ledgers => "lost ledgers",
            Self::Shards => "rune shards",
            Self::Bells => "brass bells",
        }
    }
}

/// Who or what takes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Receiver {
    Handcart,
    Scholar,
}

impl Receiver {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Handcart => "handcart",
            Self::Scholar => "stranded scholar",
        }
    }
}

/// What opens the way down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Latch {
    Lever,
    Key,
    Seal,
}

impl Latch {
    const ALL: [Self; 3] = [Self::Lever, Self::Key, Self::Seal];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Lever => "winch lever",
            Self::Key => "gate key",
            Self::Seal => "warden's seal",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Errand {
    /// Gather what lies about and hand it over.
    Gather {
        goods: Goods,
        to: Receiver,
        /// Where they wait for it.
        at: TilePos,
        /// What is still lying where.
        lying: Vec<TilePos>,
        carried: u32,
        delivered: u32,
    },
    /// Find what opens the way down, which is barred until then.
    Unbar { latch: Latch, at: TilePos, done: bool },
}

/// Something that has come of the errand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum News {
    /// One more taken up.
    Gathered { goods: Goods, carried: u32 },
    /// Some handed over, with this many still wanted.
    HandedOver { left: u32 },
    /// All of it handed over, and paid for.
    Paid { coins: u32, experience: u32 },
    /// The way down has been opened.
    Unbarred { latch: Latch, experience: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quest {
    errand: Errand,
}

impl Quest {
    /// An errand for `map`, if there is room for one.
    pub fn make(map: &Map, seed: u64) -> Option<Self> {
        let mut rng = Rng::new(seed);
        let way_in = Player::spawn(map).tile();
        let apart = |a: TilePos, b: TilePos| a.x.abs_diff(b.x) + a.y.abs_diff(b.y);
        let reachable = map.reachable();
        let mut spots: Vec<TilePos> = map
            .tiles()
            .map(|(pos, _)| pos)
            .filter(|&pos| {
                reachable.contains(&pos)
                    && map.is_passable(pos)
                    && map.cover(pos).is_none()
                    && map.rubble(pos).is_none()
                    && map.stair_at(pos).is_none()
                    && apart(pos, way_in) > 2
                    && map.stairs_down().is_none_or(|stair| apart(pos, stair) > 2)
            })
            .collect();
        // The map's own order says nothing, and a seed must keep its places.
        spots.sort();
        let gather = map.stairs_down().is_none() || rng.chance(50);
        let errand = gather.then(|| gathering(map, &mut rng, &spots)).flatten().or_else(|| {
            let stair = map.stairs_down()?;
            // Well away from both where one comes in and where one is barred.
            let mut far = spots.clone();
            far.sort_by_key(|&pos| (u32::MAX - apart(pos, way_in).min(apart(pos, stair)), pos));
            far.truncate(far.len().div_ceil(4));
            let at = pick(&mut rng, &far)?;
            let latch = Latch::ALL[rng.range(0, Latch::ALL.len() as i32 - 1) as usize];
            Some(Errand::Unbar { latch, at, done: false })
        })?;
        Some(Self { errand })
    }

    pub const fn errand(&self) -> &Errand {
        &self.errand
    }

    pub fn is_done(&self) -> bool {
        match &self.errand {
            Errand::Gather { lying, carried, .. } => lying.is_empty() && *carried == 0,
            Errand::Unbar { done, .. } => *done,
        }
    }

    /// Whether the way down is shut until the errand is done.
    pub const fn bars_stairs(&self) -> bool {
        matches!(self.errand, Errand::Unbar { done: false, .. })
    }

    /// Takes up, hands over or uses whatever the player has come to.
    pub fn update(&mut self, player: &mut Player) -> Vec<News> {
        if !player.is_alive() {
            return Vec::new();
        }
        let (x, y) = player.position();
        let within = |pos: TilePos, reach: f32| (pos.x as f32 - x).hypot(pos.y as f32 - y) <= reach;
        let mut news = Vec::new();
        match &mut self.errand {
            Errand::Gather { goods, at, lying, carried, delivered, .. } => {
                let before = lying.len();
                lying.retain(|&pos| !within(pos, PICK_REACH));
                for _ in lying.len()..before {
                    *carried += 1;
                    news.push(News::Gathered { goods: *goods, carried: *carried });
                }
                if *carried > 0 && within(*at, QUEST_REACH) {
                    *delivered += std::mem::take(carried);
                    let left = lying.len() as u32;
                    if left > 0 {
                        news.push(News::HandedOver { left });
                    } else {
                        let coins = *delivered * COINS_PER_GOOD;
                        let experience = *delivered * EXPERIENCE_PER_GOOD;
                        player.earn(coins);
                        player.gain_experience(experience);
                        news.push(News::Paid { coins, experience });
                    }
                }
            }
            Errand::Unbar { latch, at, done } => {
                if !*done && within(*at, QUEST_REACH) {
                    *done = true;
                    player.gain_experience(UNBAR_EXPERIENCE);
                    news.push(News::Unbarred { latch: *latch, experience: UNBAR_EXPERIENCE });
                }
            }
        }
        news
    }

    /// The errand and how far along it is, in a line.
    pub fn describe(&self) -> String {
        if self.is_done() {
            return "Quest done".to_string();
        }
        match &self.errand {
            Errand::Gather { goods, to, lying, carried, delivered, .. } => {
                let wanted = lying.len() as u32 + carried + delivered;
                format!(
                    "Quest: {wanted} {} for the {}  ({carried} carried, {delivered} handed over)",
                    goods.name(),
                    to.name()
                )
            }
            Errand::Unbar { latch, .. } => {
                format!("Quest: find the {} to open the way down", latch.name())
            }
        }
    }
}

fn pick(rng: &mut Rng, spots: &[TilePos]) -> Option<TilePos> {
    let last = spots.len().checked_sub(1)?;
    Some(spots[rng.range(0, last as i32) as usize])
}

/// Things scattered over `spots`, and somewhere to bring them.
fn gathering(map: &Map, rng: &mut Rng, spots: &[TilePos]) -> Option<Errand> {
    let apart = |a: TilePos, b: TilePos| a.x.abs_diff(b.x) + a.y.abs_diff(b.y);
    let rooms: Vec<TilePos> =
        spots.iter().copied().filter(|&pos| map.tile(pos) == Some(Tile::Room)).collect();
    let at = pick(rng, &rooms)?;
    let wanted = rng.range(GATHER_FEWEST as i32, GATHER_MOST as i32) as usize;
    let mut lying: Vec<TilePos> = Vec::new();
    let mut left = spots.to_vec();
    while lying.len() < wanted && !left.is_empty() {
        let pos = left.swap_remove(rng.range(0, left.len() as i32 - 1) as usize);
        if lying.iter().chain([&at]).all(|&other| apart(pos, other) >= GOODS_APART) {
            lying.push(pos);
        }
    }
    if lying.len() < GATHER_FEWEST as usize {
        return None;
    }
    let goods = Goods::ALL[rng.range(0, Goods::ALL.len() as i32 - 1) as usize];
    let to = if rng.chance(50) { Receiver::Handcart } else { Receiver::Scholar };
    Some(Errand::Gather { goods, to, at, lying, carried: 0, delivered: 0 })
}
