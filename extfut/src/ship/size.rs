//! Size matters.

use serde::{Deserialize, Serialize};

use crate::ship::hp::HP;
/// [Ship] size categories from the [smallest][ShipSize::Tiny] spaceworthy
/// to a humongous [megaship][ShipSize::Megaship].
/// 
/// Note: most [Player][crate::player::Player] ship(s) are considered small-to-medium (with some late-game exception(s)?).
///
//TODO: some comparison "examples" for mental image…
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, PartialOrd, Eq, Ord)]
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

#[inline(always)]
const fn size_idx(sz: &ShipSize) -> u32 {
    match sz {
        ShipSize::Tiny => 0,
        ShipSize::Small => 1,
        ShipSize::SmallMedium => 2,
        ShipSize::Medium => 3,
        ShipSize::LargeMedium => 4,
        ShipSize::Large => 5,
        ShipSize::VeryLarge => 6,
        ShipSize::Huge => 7,
        ShipSize::Gigantic => 8,
        ShipSize::Megaship => 9,
    }
}

impl ShipSize {
    /// Exponential armor mod.
    /// 
    /// # Armor Mod
    /// 
    /// - external armoring, partially internal too (with Tier 2+).
    /// 
    /// ## Tier 1 — Ships (idx 0–4)
    /// * Fighters → Frigates → Destroyers
    ///   Tactical combat.
    ///   Fast, lethal, maneuver‑based.
    /// ## Tier 2 — Capitals (idx 5–7)
    /// * Cruisers → Battleships → Dreadnoughts
    ///   Strategic combat.
    ///   Slow, heavy, positional.
    /// ## Tier 3 — Megastructures (idx 8–9)
    /// * Gigantic → Megaship
    ///   Civilizational combat.
    ///   Sieges, not battles.
    pub fn armor_mod(&self) -> f32 {
        let sz_idx = size_idx(self) as f32;
        // 0.22 * ((1.0 + sz_idx / 8.0).powf(sz_idx))
        if sz_idx <= 3.0 {
            // Tiny → Medium
            0.2 * (5.0_f32.powf(1.0/3.0)).powf(sz_idx)
        } else {
            // Medium+
            (1.0 / (1.0_f32 + 3.0/8.0).powf(3.0)) * (1.0 + sz_idx / 8.0).powf(sz_idx)
        }
    }

    /// Exponential hp.
    /// 
    /// As per [armor_mod\(\)][ShipSize::armor_mod] to a degree, but less dramatic.
    /// 
    /// - represents internal structure (bulkheads, mass, volume).
    /// 
    /// ## Tier 1
    /// HP rises modestly.
    /// 
    /// ## Tier 2
    /// HP becomes significant.
    /// 
    /// ## Tier 3
    /// Immense internal volume, but armor—not HP—is what makes e.g. megaships (intentionally) *absurd*.
    /// Siege targets, not "ships".
    pub fn default_hp(&self) -> HP {
        (20.0 * ((1.78_f64.powf(size_idx(self) as f64)))).into()
    }

    pub const fn sizes() -> &'static [ShipSize] {
        &[
            ShipSize::Tiny,
            ShipSize::Small,
            ShipSize::SmallMedium,
            ShipSize::Medium,
            ShipSize::LargeMedium,
            ShipSize::Large,
            ShipSize::VeryLarge,
            ShipSize::Huge,
            ShipSize::Gigantic,
            ShipSize::Megaship,
        ]
    }
}

#[cfg(test)]
mod size_tests {
    #[cfg(feature = "readout-test")]
    #[test]
    fn print_armor_and_hp_values() {
        use super::*;
        _ = env_logger::try_init();
        for sz in ShipSize::sizes() {
            log::debug!("sz = {sz:?}, am = {}, hp = {}", sz.armor_mod(), sz.default_hp());
        }
    }
}
