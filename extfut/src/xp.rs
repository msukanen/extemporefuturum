//! Xperience!
pub type XP = u32;

/// A trait for Xperienced somethings.
pub trait Xperienced : PartialXperienced {
    /// Get current XP.
    fn xp(&self) -> XP;
}

pub trait PartialXperienced {
    /// Get amount of XP required for next something or other (rank, [Grade], etc.).
    fn xp_next_rank(&self) -> XP;
}
