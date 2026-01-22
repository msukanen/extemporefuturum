use std::{fmt::Display, ops::AddAssign};

use serde::{Deserialize, Serialize};

/// Equipment rank/grade ladder.
#[derive(Debug, PartialEq, PartialOrd, Eq, Ord, Clone, Copy, Deserialize, Serialize)]
pub enum Grade {
    F, E, D, C, B,
    A, Aplus,
    S, Splus,
    SS, SSplus,
    SSS, SSSplus,
    X, Xplus,
}

impl Grade {
  pub fn is_maxed(&self) -> bool {
    *self == Self::Xplus
  }
}

impl Default for Grade {
    /// Get some default rank, which is by definition the lowest rung at [Rank::F].
    fn default() -> Self {
        Self::F
    }
}

impl Grade {
    const fn xp_next_rank(&self) -> u32 {
        match self {
            Self::F => 500,
            other => (other.prev().xp_next_rank() as f32 * 1.5) as u32,
        }
    }

    const fn next(&self) -> Self {
        match &self {
            Self::F => Self::E,
            Self::E => Self::D,
            Self::D => Self::C,
            Self::C => Self::B,
            Self::B => Self::A,
            Self::A => Self::Aplus,
            Self::Aplus => Self::S,
            Self::S => Self::Splus,
            Self::Splus => Self::SS,
            Self::SS => Self::SSplus,
            Self::SSplus => Self::SSS,
            Self::SSS => Self::SSSplus,
            Self::SSSplus => Self::X,
            Self::X => Self::Xplus,
            _last_value => *self,
        }
    }

    fn advance(&mut self) -> Self {
        *self = self.next();
        *self
    }

    /// Previous [Rank].
    const fn prev(&self) -> Self {
        match &self {
            Self::F => *self,
            Self::E => Self::F,
            Self::D => Self::E,
            Self::C => Self::D,
            Self::B => Self::C,
            Self::A => Self::B,
            Self::Aplus => Self::A,
            Self::S => Self::Aplus,
            Self::Splus => Self::S,
            Self::SS => Self::Splus,
            Self::SSplus => Self::SS,
            Self::SSS => Self::SSplus,
            Self::SSSplus => Self::SSS,
            Self::X => Self::SSSplus,
            Self::Xplus => Self::X,
        }
    }
}

pub trait Rated {
    fn grade(&self) -> Grade;
    fn pmod(&self) -> f32;
    fn is_maxed(&self) -> bool;
}

impl Display for Grade {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", match self {
            Self::F => "F",
            Self::E => "E",
            Self::D => "D",
            Self::C => "C",
            Self::B => "B",
            Self::A => "A",
            Self::Aplus => "A+",
            Self::S => "S",
            Self::Splus => "S+",
            Self::SS => "S²",
            Self::SSplus => "S²+",
            Self::SSS => "S³",
            Self::SSSplus => "S³+",
            Self::X => "X",
            Self::Xplus => "X+",
        })
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct EquipmentGrade {
    rank: Grade,
    xp: u32,
}

impl Default for EquipmentGrade {
    fn default() -> Self {
        let rank = Grade::default();
        Self {
            rank,
            xp: 0,
        }
    }
}

impl Display for EquipmentGrade {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({}/{})", self.rank, self.xp, self.xp_next_rank())
    }
}

const fn grade_pmod(grade: &Grade) -> f32 {
    match grade {
        Grade::F => 1.0,
        //TODO: more refined power grading. For now we just ramp each step up by 20%.
        _ => grade_pmod(&grade.prev()) * 1.20
    }
}

impl Rated for EquipmentGrade {
    fn grade(&self) -> Grade {
        self.rank
    }

    fn pmod(&self) -> f32 {
        grade_pmod(&self.grade())
    }
    
    fn is_maxed(&self) -> bool {
        self.xp >= self.xp_next_rank() && self.grade().is_maxed()
    }
}

impl AddAssign<u32> for EquipmentGrade {
    /// Add XP to equipment's grade.
    ///
    /// If added XP makes current XP exceed max XP, grade is upgraded (if possible);
    /// values are left at max if/when stat cap is reached.
    /// 
    fn add_assign(&mut self, rhs: u32) {
        if self.is_maxed() {
            return;
        }

        let xp = self.xp + rhs;
        if xp > self.xp_next_rank() {
            self.advance();
        } else {
            self.xp = xp;
        }
    }
}

impl EquipmentGrade {
    /// Advance to next rank, if possible.
    pub fn advance(&mut self) {
        if self.rank.is_maxed() {
            self.xp = self.xp_next_rank()
        } else {
            self.rank.advance();
            self.xp = 0;
        }
    }

    pub const fn xp_next_rank(&self) -> u32 {
        self.rank.xp_next_rank()
    }
}

#[cfg(test)]
mod grade_tests {
    use crate::grade::{EquipmentGrade, Grade, Rated};

    #[test]
    fn sanityread_xp_next_rank() {
        let _ = env_logger::try_init();
        let mut rank = Grade::default();
        loop {
            log::info!("{rank}, next XP: {}", rank.xp_next_rank());
            let old_rank = rank;
            rank.advance();
            if rank == old_rank {
                break;
            }
        }
    }

    #[test]
    fn pmod_ramping() {
        let _ = env_logger::try_init();
        let mut grade = EquipmentGrade::default();
        loop {
            log::info!("{grade}, pmod(): {}", grade.pmod());
            grade.advance();
            if grade.is_maxed() {
                log::info!("{grade} … maxed, pmod(): {}", grade.pmod());
                break;
            }
        }
    }

    #[test]
    fn gradual_levelup() {
        let _ = env_logger::try_init();
        let mut grade = EquipmentGrade::default();
        loop {
            grade += 100;
            log::info!("{grade}");
            if grade.is_maxed() {
                break;
            }
        }
    }
}