//! Some things damage related.

use crate::{error::StatError, ship::hp::HP, weapon::DamageModel};

pub type DamageValue = f64;

pub trait Damageable {
    /// Take dmg.
    /// 
    /// # Args
    /// - `dmg_model` of dmg taken.
    /// - `primary` target of dmg (or `false`— just collateral within area-of-effect).
    /// 
    /// # Returns
    /// Boom (with overflow dmg)? Or no boom.
    fn dmg(&mut self, dmg_model: DamageModel, primary: bool ) -> Option<DamageValue>;
    /// Fix dmg.
    /// 
    /// # Args
    /// - `amount` of fix.
    fn fix(&mut self, amount: DamageValue) -> Result<(), StatError>;
    /// Get current HP.
    fn hp(&self) -> &HP;
    /// Get current HP as mutable.
    fn hp_mut(&mut self) -> &mut HP;
}

pub trait Rebuildable {
    /// Rebuild from scratch, if possible.
    /// 
    /// # Returns
    /// `(time_multiplier, cost_multiplier)`, or `Err`…
    #[must_use = "May `Err`; `Ok` carries both time and cost multipliers"]
    fn rebuild(&mut self) -> Result<(f64, f64), StatError>;
}

pub trait Damager {
    /// Cause dmg.
    /// 
    /// # Args
    /// - `target` to cause damage to.
    /// - `primary` target of dmg (or `false`— just collateral within area-of-effect)
    /// 
    /// # Returns
    /// Boom (with overflow dmg)? Or no boom.
    fn dmg(&self, target: &mut impl Damageable, primary: bool) -> Option<DamageValue>;
}
