//! hp — hit points, et al.

use std::fmt::Display;

use serde::{Deserialize, Serialize};

use crate::error::StatError;

/// Hit points.
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub struct HP {
    /// Current value.
    value: f64,
    /// Max value.
    max: f64,
}

impl HP {
    /// Take dmg.
    /// 
    /// # Args
    /// - `amount` of dmg taken.
    /// 
    /// # Returns
    /// Boom (with overflow dmg)? Or no boom.
    pub fn dmg(&mut self, amount: f64) -> Option<f64> {
        let amount = amount.abs();
        self.value -= amount;
        if self.value <= 0.0 {
            self.value.abs().into()
        } else {
            None
        }
    }

    /// Fix dmg.
    /// 
    /// # Args
    /// - `amount` of fix.
    pub fn fix(&mut self, amount: f64) -> Result<(), StatError> {
        if self.value < 0.0 { return Err(StatError::UtterlyDestroyed); }
        let amount = amount.abs();
        self.value = (self.value + amount).min(self.max);
        Ok(())
    }

    /// As e.g. UI-feedable tuple, with `self.value` zero-clamped.
    pub fn state(&self) -> (f64, f64) {
        (self.value.max(0.0), self.max)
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

impl Display for HP {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:.2}/{:.2}", self.value.max(0.0), self.max)
    }
}
