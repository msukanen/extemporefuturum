//! Xperience!

use crate::rank::Rank;
pub type XP = u64;

/// A trait for Xperienced somethings.
pub trait Xperienced : PartialXperienced {
    /// Get current XP.
    fn xp(&self) -> XP;
}

pub trait PartialXperienced {
    /// Get amount of XP required for next something or other (rank, [Grade], etc.).
    fn xp_next_rank(&self) -> XP;
}

/// A trait for mutable Xperienced somethings.
pub trait XperiencedMut : Xperienced {
    /// Add `amount` of [XP].
    /// 
    /// # Returns
    /// Current [Rank] and number of [Rank] advancements.
    fn add_xp(&mut self, amount: XP) -> (Rank, Rank);
}
