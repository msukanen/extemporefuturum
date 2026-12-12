//! Items lying about on a map, which the player picks up by walking onto them.
//!
//! Whatever gets buried stays where it is, out of reach until dug out.

use crate::item::{
    FISHING_ROD,
    BRASS_BUTTON, CRACKED_CAULDRON, IRON_SCRAP, ItemKind, LEATHER_CAP, LEATHER_STRAP, ODD_PEBBLE,
    PLANK, SHOVEL, SPOON, TREASURE_MAP, WOODEN_CLUB, WORN_BOOTS,
};
use crate::map::{Map, TilePos};
use crate::player::{PLAYER_RADIUS, Player};
use crate::rng::Rng;

/// How close to an item, middle to middle, the player must come to take it.
pub const PICK_REACH: f32 = PLAYER_RADIUS + 0.25;
/// Most piles one request can scatter.
pub const MAX_SCATTERED: u32 = 200;

/// What gets scattered about, and the most of it in one place.
const LOOT: [(&ItemKind, i32); 13] = [
    (&FISHING_ROD, 1),
    (&SHOVEL, 1),
    (&WOODEN_CLUB, 1),
    (&LEATHER_CAP, 1),
    (&WORN_BOOTS, 1),
    (&SPOON, 6),
    (&IRON_SCRAP, 3),
    (&PLANK, 3),
    (&LEATHER_STRAP, 4),
    (&BRASS_BUTTON, 8),
    (&ODD_PEBBLE, 4),
    (&CRACKED_CAULDRON, 1),
    (&TREASURE_MAP, 1),
];
/// Items of a kind put down this close together go in one pile.
const TOGETHER: f32 = 0.3;

/// Some items of one kind lying in one spot.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Pile {
    pub kind: &'static ItemKind,
    /// At least 1, and no more than fit in a stack.
    pub count: u32,
    pub at: (f32, f32),
    /// Left alone until the player has stepped away from it.
    waiting: bool,
}

impl Pile {
    pub const fn new(kind: &'static ItemKind, count: u32, at: (f32, f32)) -> Self {
        Self { kind, count, at, waiting: false }
    }

    /// The tile it lies on.
    pub fn tile(&self) -> TilePos {
        TilePos::new(self.at.0.round() as i32, self.at.1.round() as i32)
    }
}

/// What came of reaching a pile.
#[derive(Debug, Clone, Copy)]
pub struct Pickup {
    pub kind: &'static ItemKind,
    pub at: (f32, f32),
    /// How many were taken.
    pub taken: u32,
    /// How many were too heavy to take along, and stay behind.
    pub left: u32,
}

/// All the items lying about on a map.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Ground {
    piles: Vec<Pile>,
}

impl Ground {
    /// Up to `count` piles of odds and ends on dry floor away from the way in,
    /// no two on the same tile.
    pub fn scatter(map: &Map, seed: u64, count: u32) -> Self {
        let way_in = Player::spawn(map).tile();
        let floor: Vec<TilePos> = map
            .tiles()
            .map(|(pos, _)| pos)
            .filter(|&pos| {
                map.is_passable(pos)
                    && map.cover(pos).is_none()
                    && map.stair_at(pos).is_none()
                    && pos.x.abs_diff(way_in.x).max(pos.y.abs_diff(way_in.y)) > 1
            })
            .collect();
        let mut rng = Rng::new(seed);
        let mut piles: Vec<Pile> = Vec::new();
        let count = count.min(MAX_SCATTERED) as usize;
        for _ in 0..count * 10 {
            if piles.len() == count || floor.is_empty() {
                break;
            }
            let pos = floor[rng.range(0, floor.len() as i32 - 1) as usize];
            if piles.iter().any(|pile| pile.tile() == pos) {
                continue;
            }
            let (kind, most) = LOOT[rng.range(0, LOOT.len() as i32 - 1) as usize];
            let number = (rng.range(1, most) as u32).min(kind.stack_limit());
            // Anywhere within the middle of the tile.
            let mut off = || rng.range(-20, 20) as f32 / 100.0;
            let at = (pos.x as f32 + off(), pos.y as f32 + off());
            piles.push(Pile::new(kind, number, at));
        }
        Self { piles }
    }

    pub fn piles(&self) -> &[Pile] {
        &self.piles
    }

    /// Lays items down, adding to a pile of the same kind right there if they
    /// all fit in it.
    pub fn put(&mut self, pile: Pile) {
        if pile.count == 0 {
            return;
        }
        let near = self.piles.iter_mut().find(|other| {
            other.kind == pile.kind
                && distance(other.at, pile.at) <= TOGETHER
                && other.count + pile.count <= other.kind.stack_limit()
        });
        match near {
            Some(other) => {
                other.count += pile.count;
                other.waiting |= pile.waiting;
            }
            None => self.piles.push(pile),
        }
    }

    /// Has the player drop up to `count` items from stack number `index` at
    /// their feet, where they stay until the player has stepped away and come
    /// back. False if there was nothing to drop.
    pub fn drop_from(&mut self, player: &mut Player, index: usize, count: u32) -> bool {
        let Some(stack) = player.remove_items(index, count) else {
            return false;
        };
        let mut pile = Pile::new(stack.kind(), stack.count(), player.position());
        pile.waiting = true;
        self.put(pile);
        true
    }

    /// Has the player take what they have come to, as far as they can carry it.
    /// What they leave, they are not offered again until they have stepped away.
    pub fn collect(&mut self, map: &Map, player: &mut Player) -> Vec<Pickup> {
        let mut pickups = Vec::new();
        if !player.is_alive() {
            return pickups;
        }
        self.piles.retain_mut(|pile| {
            if distance(pile.at, player.position()) > PICK_REACH {
                pile.waiting = false;
                return true;
            }
            if pile.waiting || !map.is_passable(pile.tile()) {
                return true;
            }
            let taken = player.pick_up(pile.kind, pile.count);
            pile.count -= taken;
            pile.waiting = pile.count > 0;
            let (kind, at, left) = (pile.kind, pile.at, pile.count);
            pickups.push(Pickup { kind, at, taken, left });
            left > 0
        });
        pickups
    }
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
