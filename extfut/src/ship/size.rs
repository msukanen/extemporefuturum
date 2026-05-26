//! Size matters.

use serde::{Deserialize, Serialize};
/// [Ship] size categories from the [smallest][ShipSize::Tiny] spaceworthy
/// to a humongous [megaship][ShipSize::Megaship].
/// 
/// Note: [Player][crate::player::Player] ship(s) are considered [smallish][ShipSize::SmallMedium] (with some late-game exception(s)?).
///
//TODO: some comparison "examples" for mental image…
#[derive(Debug, Deserialize, Serialize, PartialEq, PartialOrd, Eq, Ord)]
pub enum ShipSize {
    Tiny,
    Small,
    SmallMedium,
    Medium,
    LargeMedium,
    Large,
    VeryLarge,
    Huge,
    Gigantic,
    Megaship,
}

impl Default for ShipSize {
    /// Return a [Player][crate::player::Player]-suitable default [ShipSize].
    fn default() -> Self {
        Self::SmallMedium
    }
}
