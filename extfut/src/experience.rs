//! Experience, and the levels it adds up to.
//!
//! Like the map, this is plain Rust with no Godot types.

/// Highest level there is; the lowest is 1.
pub const MAX_LEVEL: u32 = 20;
/// Experience it takes to climb from level 1 to level 2.
pub const FIRST_STEP: u32 = 40;
/// How much more each further level takes than the one before it.
pub const STEP_GROWTH: u32 = 20;

/// All the experience it takes to be at `level`, which is clamped to
/// `1..=MAX_LEVEL`.
pub const fn threshold(level: u32) -> u32 {
    let level = if level > MAX_LEVEL { MAX_LEVEL } else { level };
    let steps = level.saturating_sub(1);
    steps * FIRST_STEP + steps * steps.saturating_sub(1) / 2 * STEP_GROWTH
}

/// Experience gathered. It is only ever added to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Experience {
    total: u32,
}

impl Experience {
    /// None yet.
    pub const fn new() -> Self {
        Self { total: 0 }
    }

    /// All of it. This goes on counting at the highest level.
    pub const fn total(self) -> u32 {
        self.total
    }

    pub const fn level(self) -> u32 {
        let mut level = 1;
        while level < MAX_LEVEL && self.total >= threshold(level + 1) {
            level += 1;
        }
        level
    }

    /// How much of the way to the next level has been covered, and how long that
    /// way is. `None` at the highest level, with nowhere further to go.
    pub const fn progress(self) -> Option<(u32, u32)> {
        let level = self.level();
        if level >= MAX_LEVEL {
            return None;
        }
        let from = threshold(level);
        Some((self.total - from, threshold(level + 1) - from))
    }

    /// Adds `points`, and returns how many levels that climbed.
    pub fn gain(&mut self, points: u32) -> u32 {
        let before = self.level();
        self.total = self.total.saturating_add(points);
        self.level() - before
    }
}
