//! The skill of swimming, which grows with practice, and what it makes of
//! being in water.
//!
//! Plain Rust with no Godot types. Placeholder figures throughout.

use crate::map::Cover;

/// The best anyone swims.
pub const MAX_SWIMMING: u32 = 10;
/// Seconds of practice for the first level; level `n` is reached at `n * n`
/// times as many in all, so each takes longer than the one before.
pub const PRACTICE_STEP: f32 = 8.0;
/// Practice a second in shallows counts for this share of that in deep water.
pub const WADING_PRACTICE: f32 = 0.25;
/// Stamina a second of swimming costs at level 0.
pub const SWIM_DRAIN: f32 = 12.0;
/// Stamina a second of wading costs at level 0.
pub const WADE_DRAIN: f32 = 1.5;
/// Each level takes this share off the cost of water.
pub const DRAIN_RELIEF: f32 = 0.07;
/// The share of speed in deep water at level 0, and what each level adds.
pub const SWIM_PACE: f32 = 0.25;
pub const SWIM_PACE_PER_LEVEL: f32 = 0.04;
/// Hit points a second lost swimming exhausted.
pub const DROWNING: f32 = 2.0;
/// The share of speed left to the exhausted, wherever they are.
pub const EXHAUSTED_PACE: f32 = 0.6;

/// How well somebody swims.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Swimming {
    practice: f32,
}

impl Swimming {
    pub const fn new() -> Self {
        Self { practice: 0.0 }
    }

    /// A swimmer of exactly `level`, at the start of it.
    pub fn of_level(level: u32) -> Self {
        let level = level.min(MAX_SWIMMING);
        Self { practice: PRACTICE_STEP * (level * level) as f32 }
    }

    pub fn level(&self) -> u32 {
        let level = (self.practice / PRACTICE_STEP).sqrt().floor() as u32;
        level.min(MAX_SWIMMING)
    }

    /// Seconds of practice, and what the next level takes, which is none once
    /// they are as good as can be.
    pub fn progress(&self) -> Option<(f32, f32)> {
        let next = self.level() + 1;
        (next <= MAX_SWIMMING).then(|| {
            let from = PRACTICE_STEP * (self.level() * self.level()) as f32;
            let to = PRACTICE_STEP * (next * next) as f32;
            (self.practice - from, to - from)
        })
    }

    /// Adds `seconds` of practice, and returns how many levels that brought.
    pub fn practise(&mut self, seconds: f32) -> u32 {
        if !seconds.is_finite() || seconds <= 0.0 {
            return 0;
        }
        let was = self.level();
        let limit = PRACTICE_STEP * (MAX_SWIMMING * MAX_SWIMMING) as f32;
        self.practice = (self.practice + seconds).min(limit);
        self.level() - was
    }
}

/// The share of their speed somebody of swimming `level` keeps on `cover`, tired
/// or not.
pub fn pace(cover: Option<Cover>, level: u32, exhausted: bool) -> f32 {
    let base = match cover {
        None | Some(Cover::Bridge | Cover::Chasm) => 1.0,
        Some(Cover::Wet) => 0.8,
        Some(Cover::Shallow) => 0.55,
        Some(Cover::Deep) => SWIM_PACE + SWIM_PACE_PER_LEVEL * level.min(MAX_SWIMMING) as f32,
    };
    if exhausted { base * EXHAUSTED_PACE } else { base }
}

/// Stamina a second in the water costs somebody of swimming `level`: none out
/// of it.
pub fn drain(cover: Option<Cover>, level: u32) -> f32 {
    let relief = 1.0 - DRAIN_RELIEF * level.min(MAX_SWIMMING) as f32;
    match cover {
        Some(Cover::Deep) => SWIM_DRAIN * relief,
        Some(Cover::Shallow) => WADE_DRAIN * relief,
        _ => 0.0,
    }
}
