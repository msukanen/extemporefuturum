//! Some sort of "ranking"…
pub type Rank = u64;

pub trait Ranked {
    fn rank(&self) -> Rank;
}
