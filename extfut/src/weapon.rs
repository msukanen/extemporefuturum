//! Weaponry, ship-vs-ship and otherwise.

use serde::{Deserialize, Serialize};

use crate::{dmg::{DamageValue, Damageable, Damager}};

/// A rough lineup of delivery speed categories.
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub enum DeliverySpeed {
    /// Meters-per-second.
    Mps { value: f32 },
    /// Relativistic speeds from considerable fraction of speed of light up to speed of light itself.
    Relativistic,
}

/// Some roughly laid kinetic delivery "modes".
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub enum DamageDelivery {
    /// A "blunt" slug; conventional guns/cannons, mass driver, etc.
    Concussive,
    /// Precision piercers; railgun etc.
    Pierce,
    /// "Shotgun" - a short range mix of Conc/Pierce.
    Flak,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub enum DamageModel {
    /// Energy weapon; lasers, plasma, EM projectors/projectiles, thermals…
    Energy { power: DamageValue, em: bool, speed: DeliverySpeed },
    /// All (near pure) kinetics from bullets and some missiles to mass driver delivered asteroid chunks.
    Kinetic { power: DamageValue, delivery: DamageDelivery, speed: DeliverySpeed },
    
    // ***For [crate::ship::hp::HP] use only*** —
    /// (Purified) direct dmg to [HP][crate::ship::hp::HP].
    HP { amount: DamageValue }
}

impl Damager for DamageModel {
    fn dmg(&self, target: &mut impl Damageable, primary: bool) -> Option<DamageValue> {
        target.dmg(*self, primary)
    }
}

/// Broad weapon type categories.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub enum Weapon {
    /// More or less pinpoint direct impact.
    Direct { model: DamageModel },
    /// Anything with considerable area-of-effect; explosive munitions. A mixture of energy and kinetic.
    AoE { primary: DamageModel, secondary: DamageModel, speed: DeliverySpeed },
    /// Solar conveyor… megaship-only tool of "total destruction".
    /*
    NOTE a direct (or even glancing) hit by solar conveyor on anything smaller than megaships
         (and certain celestical objects) will make the target cease to exist in a blink,
         its damage model is rather unique…
     */
    SolarConveyor,
}

impl Damager for Weapon {
    fn dmg(&self, target: &mut impl Damageable, primary: bool) -> Option<DamageValue> {
        match self {
            Self::Direct { model: m }    |
            Self::AoE { primary: m, .. } => m.dmg(target, primary),
            Self::SolarConveyor => {
                // TODO refine solar conveyor dmg model.
                DamageValue::MAX.into()
            },
        }
    }
}
