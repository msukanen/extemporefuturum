//! Gender or lack of such thereof.

use dicebag::{DiceExt, lo, HiLo};

/// Some genders (or lack of such).
/// 
/// These are strictly *biological* and have nothing to do with
/// anyone's personal ideas about their own gender identity.
pub enum Gender {
    Female,
    Male,
    /// For non-binary alien species that have (possibly more than two) genders that do not map as male/female.
    Multi { id: u32, num: u32 },
    /// Machines, robots, space jelly, etc.
    NotApplicable,
    /// Not-yet-assigned. A default for RNG.
    NotYetAssigned,
}

impl Default for Gender {
    fn default() -> Self {
        Self::NotYetAssigned
    }
}

impl Gender {
    /// Get random human (or other binary species') gender.
    pub fn rnd_human() -> Self {
        if lo!() { Self::Male } else { Self::Female }
    }

    /// Get random non-binary species' gender.
    pub fn rnd_multi(num: u32) -> Self {
        Self::Multi { id: 1.d(num as usize), num }
    }

    /// Get (not-so-)random non-binary species' gender.
    pub fn rnd_hermaphrodite(num: u32) -> Self {
        Self::Multi { id: 0, num }
    }

    /// Is the specimen hermaphrodite?
    pub fn is_hermaphrodite(&self) -> bool {
        match self {
            Self::Multi { id: 0, .. } => true,
            _ => false
        }
    }
}
