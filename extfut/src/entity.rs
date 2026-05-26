use serde::{Deserialize, Serialize};

use crate::{rank::{Rank, Ranked}, ship::Ship, xp::{PartialXperienced, XP, Xperienced, XperiencedMut}};

/// Some entity - maybe a player, enemy, or an angry badger.
#[derive(Debug, Deserialize, Serialize)]
pub struct Entity {
    pub name: String,
    pub ship: Ship,

    rank: Rank,
    xp: XP,
    next_xp: XP,
}

impl Xperienced for Entity {
    fn xp(&self) -> XP {
        self.xp
    }
}

impl PartialXperienced for Entity {
    fn xp_next_rank(&self) -> XP {
        self.next_xp
    }
}

impl XperiencedMut for Entity {
    fn add_xp(&mut self, amount: XP) -> (Rank, Rank) {
        let mut advances = 0;
        self.xp += amount;
        
        while self.xp > self.next_xp {
            advances += 1;
            self.rank += 1;
            self.xp -= self.next_xp;
            self.next_xp = self.next_xp * 110 / 100;
        }

        (self.rank, advances)
    }
}

impl Default for Entity {
    fn default() -> Self {
        Self {
            name: "<no-name>".into(),
            ship: Ship::default(),
            rank: 0,
            xp: 0,
            next_xp: 100,
        }
    }
}

impl Ranked for Entity {
    fn rank(&self) -> Rank {
        self.rank
    }
}
