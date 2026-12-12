//! The knack of finding what is hidden: secret rooms.
//!
//! Like the map, this is plain Rust with no Godot types.

/// What a rank up adds, as a percentage of what is still left to learn.
pub const SEARCH_RANK_PERCENT: u32 = 10;
/// How much of the skill is of use without looking for anything, in percent.
pub const PASSIVE_PERCENT: u32 = 50;

/// How good somebody is at finding hidden things, from 0 to 100 percent. Every
/// hidden thing has a difficulty below 100, and is found by a skill above it,
/// so trying again without having got better does no good.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Search {
    percent: f32,
}

impl Search {
    /// Knowing nothing yet.
    pub const fn new() -> Self {
        Self { percent: 0.0 }
    }

    pub const fn percent(self) -> f32 {
        self.percent
    }

    /// Gets better by [SEARCH_RANK_PERCENT] of the way left to 100, and returns
    /// by how much that was.
    pub fn rank_up(&mut self) -> f32 {
        let gain = (100.0 - self.percent).max(0.0) * SEARCH_RANK_PERCENT as f32 / 100.0;
        self.percent += gain;
        gain
    }

    /// Whether something this hard to find is noticed in passing.
    pub fn notices(self, difficulty: u32) -> bool {
        self.percent * PASSIVE_PERCENT as f32 / 100.0 > difficulty as f32
    }

    /// Whether looking for it finds it.
    pub fn finds(self, difficulty: u32) -> bool {
        self.percent > difficulty as f32
    }
}
