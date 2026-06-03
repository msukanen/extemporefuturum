//! Entity — NPCs, Player, etc.
//! 
use extfut_pm::{PartialXperienced, Xperienced, XperiencedMut};
use serde::{Deserialize, Serialize};

pub mod gender;

use crate::{HP, designation::Named, dmg::Damageable, error::StatError, rank::{Rank, Ranked}, ship::Ship, weapon::DamageModel, xp::XP};

/// Some entity - maybe a player, enemy, or an angry badger.
#[derive(Debug, Deserialize, Serialize, Xperienced, PartialXperienced, XperiencedMut)]
pub struct Entity {
    name: String,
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
    fn dmg(&mut self, dmg_model: DamageModel, primary: bool) -> Option<f64> {
        self.hp.dmg(dmg_model, primary)
    }

    // "Where's the bandages again?"
    fn fix(&mut self, amount: f64) -> Result<(), StatError> {
        self.hp.fix(amount)
    }

    fn hp(&self) -> &HP {
        &self.hp
    }

    fn hp_mut(&mut self) -> &mut HP {
        &mut self.hp
    }
}

impl Named for Entity {
    fn name<'a>(&'a self) -> &'a str {
        &self.name
    }

    fn set_name(&mut self, name: &str) {
        self.name = name.into();
    }
}
