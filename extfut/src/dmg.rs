//! Some things damage related.

use crate::error::StatError;

pub trait Damageable {
    /// Take dmg.
    /// 
    /// # Args
    /// - `amount` of dmg taken.
    /// 
    /// # Returns
    /// Boom (with overflow dmg)? Or no boom.
    fn dmg(&mut self, amount: f64) -> Option<f64>;
    /// Fix dmg.
    /// 
    /// # Args
    /// - `amount` of fix.
    fn fix(&mut self, amount: f64) -> Result<(), StatError>;
}

pub trait Rebuildable {
    /// Rebuild from scratch, if possible.
    /// 
    /// # Returns
    /// `(time_multiplier, cost_multiplier)`, or `Err`…
    #[must_use = "May `Err`; `Ok` carries both time and cost multipliers"]
    fn rebuild(&mut self) -> Result<(f64, f64), StatError>;
}
