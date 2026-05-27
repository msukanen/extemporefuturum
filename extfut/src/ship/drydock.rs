//! Drydock operations!

use crate::{error::StatError, ship::{Ship, size::ShipSize}};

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
    pub fn rebuild(&self, ship: &mut Ship) -> Result<(), StatError> {
        if ship.size > self.max_ship_size {
            if !self.frontier_mode {
                return Err(StatError::TooLargeForDrydock);
            }
            // TODO frontier cost/time multi, etc.
        }
        
        ship.hp.set_value(f64::MAX)
    }
}
