//! Corridor routing: A* over the tile grid, where the cost function decides
//! whether the result runs straight or wanders.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use super::TilePos;

/// Cost of entering a tile, and the extra cost if doing so means turning.
pub(super) struct StepCost {
    pub step: u32,
    pub turn: u32,
}

const STEPS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
const NO_HEADING: u8 = 4;

/// A tile together with the direction it was entered from.
type State = (TilePos, u8);

/// The cheapest 4-connected path from `start` to `goal` inside the inclusive
/// bounds. `min_step` must not exceed any step cost.
///
/// Every tile inside the bounds is passable, so a path always exists when both
/// ends lie inside them.
pub(super) fn route(
    start: TilePos,
    goal: TilePos,
    (min, max): (TilePos, TilePos),
    min_step: u32,
    cost: impl Fn(TilePos) -> StepCost,
) -> Vec<TilePos> {
    let estimate = |p: TilePos| min_step * (p.x.abs_diff(goal.x) + p.y.abs_diff(goal.y));
    let mut best: HashMap<State, (u32, Option<State>)> = HashMap::new();
    let mut open = BinaryHeap::new();
    best.insert((start, NO_HEADING), (0, None));
    open.push(Reverse((estimate(start), 0, start, NO_HEADING)));

    while let Some(Reverse((_, so_far, pos, heading))) = open.pop() {
        if best[&(pos, heading)].0 < so_far {
            continue; // superseded by a cheaper entry
        }
        if pos == goal {
            let mut path = vec![pos];
            let mut state = (pos, heading);
            while let Some(previous) = best[&state].1 {
                path.push(previous.0);
                state = previous;
            }
            path.reverse();
            return path;
        }
        for (next_heading, (dx, dy)) in (0u8..).zip(STEPS) {
            let next = pos.offset(dx, dy);
            if next.x < min.x || next.y < min.y || next.x > max.x || next.y > max.y {
                continue;
            }
            let StepCost { step, turn } = cost(next);
            let turning = heading != NO_HEADING && heading != next_heading;
            let total = so_far + step + if turning { turn } else { 0 };
            let state = (next, next_heading);
            if best.get(&state).is_none_or(|&(known, _)| total < known) {
                best.insert(state, (total, Some((pos, heading))));
                open.push(Reverse((total + estimate(next), total, next, next_heading)));
            }
        }
    }
    unreachable!("no path from {start:?} to {goal:?}: an end lies outside the bounds")
}
