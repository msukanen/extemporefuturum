//! hp — hit points, et al.

use std::fmt::Display;

use serde::{Deserialize, Serialize};

use crate::{consts::EPS, dmg::Damageable, error::StatError};

/// Hit points.
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub struct HP {
    /// Current value.
    value: f64,
    /// Max value.
    max: f64,
}

const HP_CRIT: f64 = 0.2;
const HP_STABLE: f64 = 0.8;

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
            if self.value <= EPS { HPState::Wrecked }
            else if ratio <= HP_CRIT + EPS { HPState::Critical }
            else if ratio <= HP_STABLE - EPS { HPState::Damaged }
            else { HPState::Stable };
        (self.value.max(0.0), self.max, hp_state)
    }

    /// Get current value.
    pub fn value(&self) -> f64 { self.value }
    /// ***DRYDOCK*** – Set current value.
    /// 
    /// - Negative values will `Err`.
    /// - Actual `value` is clamped to `self.max`.
    pub(in crate::ship) fn set_value(&mut self, value: f64) -> Result<(), StatError> {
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
    pub(in crate::ship) fn set_max(&mut self, value: f64) -> Result<(), StatError> {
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
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        self.value.partial_cmp(&other.value)
    }
}

impl Damageable for HP {
    fn dmg(&mut self, amount: f64) -> Option<f64> {
        let amount = amount.abs();
        self.value -= amount;
        if self.value <= 0.0 {
            self.value.abs().into()
        } else {
            None
        }
    }

    fn fix(&mut self, amount: f64) -> Result<(), StatError> {
        if self.value < 0.0 { return Err(StatError::UtterlyDestroyed); }
        let amount = amount.abs();
        self.value = (self.value + amount).min(self.max);
        Ok(())
    }
}

#[cfg(test)]
mod hp_tests {
    use crate::{dmg::Damageable, ship::{Ship, hp::HPState}};

    #[test]
    fn hp_set_max_clamps_current() {
        let mut s = Ship::default();
        let curr_hp = s.hp;
        s.hp.set_max(curr_hp.value - 10.0).unwrap();
        assert!(s.hp < curr_hp, "{} should be smaller than {}", s.hp, curr_hp);
    }

    #[test]
    fn hp_states() {
        let mut s = Ship::default();
        let max = s.hp.max();

        assert!(matches!(s.hp.state(), (_,_,HPState::Stable)));
        s.dmg(0.20 * max);
        assert!(matches!(s.hp.state(), (_,_,HPState::Stable)));
        s.dmg(0.01 * max);
        assert!(matches!(s.hp.state(), (_,_,HPState::Damaged)));
        
        s.hp.set_value(f64::MAX).unwrap();
        
        s.dmg(0.799 * max);
        assert!(matches!(s.hp.state(), (_,_,HPState::Damaged)));
        s.dmg(0.001 * max);
        assert!(matches!(s.hp.state(), (_,_,HPState::Critical)));
        s.dmg(max);
        assert!(matches!(s.hp.state(), (_,_,HPState::Wrecked)));
    }
}
