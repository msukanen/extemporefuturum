//! Armoring.

use extfut_pm::Graded;
use serde::{Deserialize, Serialize};

use crate::{grade::Grade, ship::size::ShipSize};

pub type ArmorValue = f32;

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub enum ArmorEff {
    Energy { ae: f32, ex: bool },
    Kinetic { ae: f32, ex: bool },
    Universal { ae: f32, ex: bool },
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, Graded)]
/// Armoring details.
pub struct Armor {
    /// Flat reduction.
    ar: ArmorValue,
    grade: Grade,
    pm: ArmorEff,
}

impl Armor {
    pub fn default(sz: ShipSize) -> Self {
        Self::from(sz.armor_mod())
    }
}

impl From<ArmorValue> for Armor {
    fn from(value: ArmorValue) -> Self {
        Self {
            ar: value,
            grade: Grade::default(),
            pm: ArmorEff::Universal { ae: 1.0, ex: false }
        }
    }
}
