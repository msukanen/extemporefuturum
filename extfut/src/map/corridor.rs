//! Corridor routing: A* over the tile grid, where the cost function decides
//! whether the result runs straight or wanders.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use super::TilePos;
use crate::rng::Rng;

/// Straight-line tiles of corridor per detour, and the most detours it gets.
const DETOUR_SPACING: i32 = 14;
const MAX_DETOURS: i32 = 3;

/// Points off the straight line from `start` to `goal` for a corridor to pass
/// through, alternating sides, each at most `reach` tiles away.
///
/// A point that is not `open` is pulled towards the line, and dropped if no
/// closer spot is open either. The same `rng` state gives the same pattern for
/// any `reach`, only scaled.
pub(super) fn detours(
    rng: &mut Rng,
    start: TilePos,
    goal: TilePos,
    reach: i32,
    open: impl Fn(TilePos) -> bool,
) -> Vec<TilePos> {
    if reach <= 0 {
        return Vec::new();
    }
    let (dx, dy) = (f64::from(goal.x - start.x), f64::from(goal.y - start.y));
    let length = (dx * dx + dy * dy).sqrt();
    if length < 1.0 {
        return Vec::new();
    }
    let count = (length as i32 / DETOUR_SPACING).clamp(1, MAX_DETOURS);
    let first_side = if rng.chance(50) { 1.0 } else { -1.0 };
    (1..=count)
        .filter_map(|number| {
            let along = f64::from(number) / f64::from(count + 1);
            let side = if number % 2 == 1 { first_side } else { -first_side };
            let share = f64::from(rng.range(60, 100)) / 100.0;
            // Full distance first, then three quarters, a half and a quarter.
            (1..=4).rev().find_map(|quarters| {
                let away = side * share * f64::from(reach * quarters) / 4.0;
                let point = TilePos::new(
                    start.x + (dx * along - dy / length * away).round() as i32,
                    start.y + (dy * along + dx / length * away).round() as i32,
                );
                open(point).then_some(point)
            })
        })
        .collect()
}

/// Cuts out every loop and dead-end spur, so that no tile is visited twice.
pub(super) fn erase_loops(path: &[TilePos]) -> Vec<TilePos> {
    let mut kept: Vec<TilePos> = Vec::with_capacity(path.len());
    let mut at: HashMap<TilePos, usize> = HashMap::new();
    for &pos in path {
        if let Some(&earlier) = at.get(&pos) {
            for dropped in kept.drain(earlier + 1..) {
                at.remove(&dropped);
            }
        } else {
            at.insert(pos, kept.len());
            kept.push(pos);
        }
    }
    kept
}

/// Cost of entering a tile, and the extra cost if doing so means turning.
pub(super) struct StepCost {
    pub step: u32,
    pub turn: u32,
}

const STEPS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
const NO_HEADING: u8 = 4;

/// A tile, the direction it was entered from, and how many steps in that
/// direction led there (counted only as far as it matters).
type State = (TilePos, u8, u8);

/// The cheapest 4-connected path from `start` to `goal` inside the inclusive
/// bounds. `min_step` must not exceed any step cost.
///
/// Between two turns the path runs at least `min_run` tiles, which keeps a wide
/// corridor from doubling up on itself in tight zigzags.
///
/// Every tile inside the bounds is passable, so with ends well inside roomy
/// bounds a path always exists.
pub(super) fn route(
    start: TilePos,
    goal: TilePos,
    (min, max): (TilePos, TilePos),
    min_step: u32,
    min_run: u8,
    cost: impl Fn(TilePos) -> StepCost,
) -> Vec<TilePos> {
    let estimate = |p: TilePos| min_step * (p.x.abs_diff(goal.x) + p.y.abs_diff(goal.y));
    let mut best: HashMap<State, (u32, Option<State>)> = HashMap::new();
    let mut open = BinaryHeap::new();
    best.insert((start, NO_HEADING, 0), (0, None));
    open.push(Reverse((estimate(start), 0, (start, NO_HEADING, 0))));

    while let Some(Reverse((_, so_far, current))) = open.pop() {
        if best[&current].0 < so_far {
            continue; // superseded by a cheaper entry
        }
        let (pos, heading, run) = current;
        if pos == goal {
            let mut path = vec![pos];
            let mut state = current;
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
            let turning = heading != NO_HEADING && heading != next_heading;
            if turning && run < min_run {
                continue;
            }
            let StepCost { step, turn } = cost(next);
            let total = so_far + step + if turning { turn } else { 0 };
            let next_run = if heading == next_heading {
                run.saturating_add(1).min(min_run)
            } else {
                1
            };
            let state = (next, next_heading, next_run);
            if best.get(&state).is_none_or(|&(known, _)| total < known) {
                best.insert(state, (total, Some(current)));
                open.push(Reverse((total + estimate(next), total, state)));
            }
        }
    }
    unreachable!("no path from {start:?} to {goal:?}: an end lies outside the bounds")
}
