use extfut_pm::{PartialXperienced, Xperienced, XperiencedMut};
use serde::{Deserialize, Serialize};

use crate::{rank::{Rank, Ranked}, ship::Ship, xp::XP};

/// Some entity - maybe a player, enemy, or an angry badger.
#[derive(Debug, Deserialize, Serialize, Xperienced, PartialXperienced, XperiencedMut)]
pub struct Entity {
    pub name: String,
    pub ship: Ship,

    rank: Rank,
    xp: XP,
    next_xp: XP,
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
