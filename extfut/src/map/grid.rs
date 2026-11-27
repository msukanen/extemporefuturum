//! A dense set of tile positions, for quick flood fills.

use super::TilePos;

#[derive(Debug, Clone)]
pub(super) struct Grid {
    min: TilePos,
    width: i32,
    cells: Vec<bool>,
}

impl Grid {
    /// An empty set covering the inclusive bounds.
    pub fn new((min, max): (TilePos, TilePos)) -> Self {
        let width = max.x - min.x + 1;
        let height = max.y - min.y + 1;
        Self { min, width, cells: vec![false; (width * height) as usize] }
    }

    fn index(&self, pos: TilePos) -> Option<usize> {
        let (x, y) = (pos.x - self.min.x, pos.y - self.min.y);
        if x < 0 || x >= self.width || y < 0 {
            return None;
        }
        let index = (y * self.width + x) as usize;
        (index < self.cells.len()).then_some(index)
    }

    /// Positions outside the bounds are never members.
    pub fn contains(&self, pos: TilePos) -> bool {
        self.index(pos).is_some_and(|index| self.cells[index])
    }

    /// Adds or removes a position; those outside the bounds are ignored.
    pub fn set(&mut self, pos: TilePos, member: bool) {
        if let Some(index) = self.index(pos) {
            self.cells[index] = member;
        }
    }

    pub fn len(&self) -> usize {
        self.cells.iter().filter(|&&member| member).count()
    }

    pub fn positions(&self) -> impl Iterator<Item = TilePos> {
        (0..).zip(&self.cells).filter(|&(_, &member)| member).map(|(index, _)| {
            self.min.offset(index % self.width, index / self.width)
        })
    }

    /// The positions where a square of side `size`, with that position as its
    /// lowest corner, lies wholly within the set.
    pub fn eroded(&self, size: i32) -> Self {
        let mut result = self.clone();
        for pos in self.positions() {
            let fits = (0..size).all(|dy| (0..size).all(|dx| self.contains(pos.offset(dx, dy))));
            result.set(pos, fits);
        }
        result
    }

    /// The members joined to any of the `starts` by steps between members.
    pub fn fill(&self, starts: impl IntoIterator<Item = TilePos>) -> Self {
        let mut seen = Self { cells: vec![false; self.cells.len()], ..*self };
        let mut queue = Vec::new();
        let visit = |pos: TilePos, seen: &mut Self, queue: &mut Vec<TilePos>| {
            if self.contains(pos) && !seen.contains(pos) {
                seen.set(pos, true);
                queue.push(pos);
            }
        };
        for start in starts {
            visit(start, &mut seen, &mut queue);
        }
        while let Some(pos) = queue.pop() {
            for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                visit(pos.offset(dx, dy), &mut seen, &mut queue);
            }
        }
        seen
    }
}
