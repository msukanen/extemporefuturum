//! Ship Engines

use dicebag::percentage_chance_of;
use extfut_pm::Graded;
use serde::{Deserialize, Serialize};

use crate::{HP, grade::Grade, ship::{hp::HPState, size::ShipSize}};

/// Ship engine.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, Graded)]
pub struct Engine {
    hp: HP,
    grade: Grade,
}

impl Engine {
    /// Generate default civilian grade engine.
    pub fn default_civilian(ship_size: ShipSize) -> Self {
        Self {
            hp: ship_size.default_hp() / 10.0,
            grade: Grade::Civilian,
        }
    }

    /// Engine's efficiency from "dead in water" to fully functional — \[0.0, 1.0\] range.
    pub fn efficiency(&self) -> f64 {
        let (curr_hp, max_hp, state) = self.hp.state();
        match self.grade {
            Grade::DIY => match state {
                HPState::Critical => percentage_chance_of!(50, f curr_hp/max_hp),
                HPState::Damaged  => curr_hp / max_hp,
                HPState::Stable   => 1.0,
                HPState::Wrecked  => 0.0,
            },

            Grade::Civilian => match state {
                HPState::Damaged  => curr_hp / max_hp,
                HPState::Stable   => 1.0,
                HPState::Wrecked  |
                HPState::Critical => 0.0,
            },

            Grade::Industrial => match state {
                HPState::Stable   => 1.0,
                HPState::Damaged  => (curr_hp / max_hp).max(0.4),
                HPState::Critical => 0.2,
                HPState::Wrecked  => 0.0,
            },

            Grade::Patrol { experimental } => match state {
                HPState::Stable   => 1.0,
                HPState::Damaged  => curr_hp / max_hp,
                HPState::Critical => if experimental { 0.1 } else { 0.0 },
                HPState::Wrecked  => 0.0,
            },

            Grade::Military { experimental } => match state {
                HPState::Stable   => 1.0,
                HPState::Damaged  => {
                    let ratio = curr_hp / max_hp;
                    if experimental {
                        (ratio * 1.2).max(0.4) // overdrive compensation
                    } else {
                        ratio.max(0.3)
                    }
                }
                HPState::Critical => if experimental { 0.3 } else { 0.2 },
                HPState::Wrecked  => 0.0,
            }
        }
    }
}
