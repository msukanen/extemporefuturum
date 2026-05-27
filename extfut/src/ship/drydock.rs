//! Drydock operations!

use crate::{dmg::{Damageable, Rebuildable}, error::StatError, ship::{Ship, size::ShipSize}};

pub struct Drydock {
    pub max_ship_size: ShipSize,
    pub frontier_mode: bool,
}

impl Drydock {
    /// Fix given `ship` by `amount`, if possible.
    pub fn fix(&self, ship: &mut Ship, amount: f64) -> Result<(), StatError> {
        ship.fix(amount)
    }

    /// Rebuild given `ship` to just about straight-from-factory condition.
    /// 
    /// Unlike simple [fix\(\)][Drydock::fix], this will restore even a complete
    /// wreck (provided that one can pay for it…).
    /// 
    /// # Returns
    /// `Ok((time_multiplier, cost_multiplier))`.
    /// 
    #[must_use = "May `Err`; `Ok` carries both time and cost multipliers"]
    pub fn rebuild(&self, ship: &mut Ship) -> Result<(f64, f64), StatError> {
        let (time_m, cost_m) = {
            let gap = (ship.size as i32 - self.max_ship_size as i32).max(0);
            if gap > 0 && !self.frontier_mode {
                return Err(StatError::TooLargeForDrydock);
            }

            (
                // takes a while …
                1.0 + gap as f64 * 2.5,
                // … and costs potentially a fortune.
                1.0 + gap as f64 * 3.0,
            )
        };
        
        let (rb_t, rb_c) = ship.rebuild()?;
        Ok((time_m * rb_t, cost_m * rb_c))
    }
}
