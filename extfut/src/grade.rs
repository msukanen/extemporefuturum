//! Gear grades.
//! 
//! Grades range from DIY junk in quality/capabilities up to military stuff.
//! 
//! Experimental things may or may not be better than their basic grade
//! suggests. They can be, and they can also perform worse. Quirky at best…
//! 

use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub enum Grade {
    /// DIY stuff. *Some* DIY stuff may be of exceptional quality but
    /// in most cases it's bits and bobs haphazardly juryrigged.
    DIY,
    /// Civilian gear; relatively trustworthy.
    Civilian,
    /// Industrial gear; heavy duty, *very* reliable under duress.
    Industrial,
    /// Patrol/police gear; better in some ways than civilian stuff.
    /// Illegal for civilians. May be experimental.
    Patrol { experimental: bool },
    /// Military gear; better in some ways than [Patrol][Grade::Patrol] stuff.
    /// Illegal for any other than active military. May be experimental (and
    /// quite often is).
    Military { experimental: bool },
}

impl Default for Grade {
    fn default() -> Self {
        Self::Civilian
    }
}

pub trait Graded {
    fn grade(&self) -> &Grade;
}
