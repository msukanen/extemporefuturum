//! Stamina: what swimming and the like use up, and what rest gives back.
//!
//! Plain Rust with no Godot types. Spending it all leaves somebody exhausted,
//! which lasts until a fair share of it has come back.

/// Stamina somebody has at the first level.
pub const BASE_STAMINA: u32 = 100;
/// What each level climbed adds to it.
pub const STAMINA_PER_LEVEL: u32 = 5;
/// Stamina that comes back each second of rest.
pub const REGAIN_PER_SECOND: f32 = 8.0;
/// The share of the capacity that must be back for the exhausted to be fit again.
pub const RESTED_SHARE: f32 = 0.25;

/// The most stamina somebody of `level` (from 1) can have.
pub const fn capacity(level: u32) -> u32 {
    BASE_STAMINA + STAMINA_PER_LEVEL * level.saturating_sub(1)
}

/// How much is left, and whether it ever ran out and has yet to recover.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Stamina {
    current: f32,
    exhausted: bool,
}

impl Stamina {
    /// A full measure for the first level.
    pub const fn new() -> Self {
        Self { current: BASE_STAMINA as f32, exhausted: false }
    }

    /// What is left, from 0 up to the capacity.
    pub const fn current(&self) -> f32 {
        self.current
    }

    /// Whether it ran out, and not enough has come back since.
    pub const fn is_exhausted(&self) -> bool {
        self.exhausted
    }

    /// Uses up `amount`, as far as there is any. Running out exhausts.
    pub fn spend(&mut self, amount: f32) {
        if !amount.is_finite() || amount <= 0.0 {
            return;
        }
        self.current = (self.current - amount).max(0.0);
        if self.current <= 0.0 {
            self.exhausted = true;
        }
    }

    /// Lets `seconds` of rest pass, up to `capacity`.
    pub fn regain(&mut self, seconds: f32, capacity: u32) {
        if !seconds.is_finite() || seconds <= 0.0 {
            return;
        }
        let capacity = capacity as f32;
        self.current = (self.current + REGAIN_PER_SECOND * seconds).min(capacity);
        if self.exhausted && self.current >= capacity * RESTED_SHARE {
            self.exhausted = false;
        }
    }

    /// Fills it up to `capacity` at once, and the exhausted are fit again.
    pub fn refill(&mut self, capacity: u32) {
        self.current = capacity as f32;
        self.exhausted = false;
    }

    /// Keeps what is left within `capacity`.
    pub fn fit_to(&mut self, capacity: u32) {
        self.current = self.current.min(capacity as f32);
    }

    /// Adds to what is left as the capacity grows by `amount`.
    pub fn grow(&mut self, amount: u32) {
        self.current += amount as f32;
    }
}

impl Default for Stamina {
    fn default() -> Self {
        Self::new()
    }
}
