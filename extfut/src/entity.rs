use extfut_pm::{PartialXperienced, Xperienced, XperiencedMut};
use serde::{Deserialize, Serialize};

use crate::{dmg::Damageable, error::StatError, rank::{Rank, Ranked}, ship::{Ship, hp::HP}, xp::XP};

/// Some entity - maybe a player, enemy, or an angry badger.
#[derive(Debug, Deserialize, Serialize, Xperienced, PartialXperienced, XperiencedMut)]
pub struct Entity {
    pub name: String,
    pub ship: Ship,

    rank: Rank,
    xp: XP,
    next_xp: XP,

    hp: HP,
}

impl Default for Entity {
    fn default() -> Self {
        Self {
            name: "<no-name>".into(),
            ship: Ship::default(),
            rank: 0,
            xp: 0,
            next_xp: 100,
            hp: HP::from(100),
        }
    }
}

impl Ranked for Entity {
    fn rank(&self) -> Rank {
        self.rank
    }
}

impl Damageable for Entity {
    // "Owie!"
    fn dmg(&mut self, amount: f64) -> Option<f64> {
        self.hp.dmg(amount)
    }

    // "Where's the bandages again?"
    fn fix(&mut self, amount: f64) -> Result<(), StatError> {
        self.hp.fix(amount)
    }
}
