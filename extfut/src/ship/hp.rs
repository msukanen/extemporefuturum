//! hp — hit points, et al.

use std::{fmt::Display, ops::Div};

use serde::{Deserialize, Serialize};

use crate::{consts::EPSILON, dmg::Damageable, error::StatError, weapon::DamageModel};

/// Hit points.
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub struct HP {
    /// Current value.
    value: f64,
    /// Max value.
    max: f64,
}

const HP_STABLE: f64 = 0.8; // ≥80%
const HP_CRIT: f64 = 0.2;   // ≤20%

/// Rough HP states.
pub enum HPState {
    /// HP a-ok.
    Stable,
    /// Clearly damaged.
    Damaged,
    /// HP critically low.
    Critical,
    /// Wrecked, dead, toast, scattered into the wind (or vacuum)…
    Wrecked,
}

impl HP {
    /// As e.g. UI-feedable tuple, with `self.value` zero-clamped.
    pub fn state(&self) -> (f64, f64, HPState) {
        let ratio = self.value / self.max;
        let hp_state =
            if self.value <= EPSILON { HPState::Wrecked }
            else if ratio <= HP_CRIT + EPSILON { HPState::Critical }
            else if ratio <= HP_STABLE - EPSILON { HPState::Damaged }
            else { HPState::Stable };
        (self.value.max(0.0), self.max, hp_state)
    }

    /// Get current value.
    pub fn value(&self) -> f64 { self.value }
    /// ***DRYDOCK*** – Set current value.
    /// 
    /// - Negative values will `Err`.
    /// - Actual `value` is clamped to `self.max`.
    /// 
    pub fn set_value(&mut self, value: f64) -> Result<(), StatError> {
        if value < 0.0 { return Err(StatError::NoNegativeAllowed); }
        self.value = value.min(self.max);
        Ok(())
    }
    
    /// Get current max.
    pub fn max(&self) -> f64 { self.max }
    /// ***DRYDOCK*** – Set current max.
    /// 
    /// - Negative values will `Err`.
    /// - Zero will `Err`.
    /// - `self.current` is dragged down to `self.max` if currently higher.
    /// 
    pub fn set_max(&mut self, value: f64) -> Result<(), StatError> {
        if value < 0.0 { return Err(StatError::NoNegativeAllowed); }
        else if value <= f64::EPSILON { return Err(StatError::NoZeroAllowed); }
        self.max = value;
        if self.value > self.max {
            self.value = self.max;
        }
        Ok(())
    }
}

impl From<f64> for HP {
    fn from(value: f64) -> Self {
        Self {
            max: value,
            value
        }
    }
}

impl From<i32> for HP {
    fn from(value: i32) -> Self {
        Self::from(value as f64)
    }
}

impl Display for HP {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:.2}/{:.2}", self.value.max(0.0), self.max)
    }
}

impl PartialEq for HP {
    fn eq(&self, other: &Self) -> bool {
        (self.value - other.value).abs() < 0.0001
    }
}

impl PartialOrd for HP {
    #[inline(always)]
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        (*self).partial_cmp(&other)
    }
}

impl PartialEq<&HP> for HP {
    #[inline(always)]
    fn eq(&self, other: &&HP) -> bool {
        self.eq(*other)
    }
}

impl PartialOrd<&HP> for HP {
    #[inline(always)]
    fn partial_cmp(&self, other: &&HP) -> Option<std::cmp::Ordering> {
        self.partial_cmp(*other)
    }
}

impl PartialEq<HP> for &HP {
    #[inline(always)]
    fn eq(&self, other: &HP) -> bool {
        other.eq(self)
    }
}

impl PartialOrd<HP> for &HP {
    fn partial_cmp(&self, other: &HP) -> Option<std::cmp::Ordering> {
        self.value.partial_cmp(&other.value)
    }
}

impl Div<f64> for HP {
    type Output = Self;
    /// Divide HP by some value.
    /// 
    /// Note that HP-div is **not** meant for lengthy math and we
    /// make some decision(s) in it which might make mathematicians weep…
    fn div(self, rhs: f64) -> Self::Output {
        let rhs = rhs.max(1e-9);
        Self {
            value: self.value / rhs,
            max: self.max
        }
    }
}

impl Damageable for HP {
    /// Take dmg.
    /// 
    /// # Args
    /// - `dmg_model` of incoming damage.
    /// 
    /// # Panic
    /// If `dmg_model` is not [DamageModel::HP] at this point.
    /// 
    fn dmg(&mut self, dmg_model: DamageModel, _: bool) -> Option<f64> {
        match dmg_model {
            DamageModel::HP { amount } => {
                let amount = amount.abs();
                self.value -= amount;
                if self.value <= 0.0 {
                    self.value.abs().into()
                } else {
                    None
                }
            }

            _ => panic!("Incorrect dmg_model {dmg_model:?}; should be DamageModel::HP instead!")
        }
    }

    fn fix(&mut self, amount: f64) -> Result<(), StatError> {
        if self.value < 0.0 { return Err(StatError::UtterlyDestroyed); }
        let amount = amount.abs();
        self.value = (self.value + amount).min(self.max);
        Ok(())
    }

    fn hp(&self) -> &HP { self }
    fn hp_mut(&mut self) -> &mut HP { self }
}
