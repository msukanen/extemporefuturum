//! Shaves surplus tiles off corridors that ended up wider than asked.

use std::collections::{BTreeMap, HashSet};

use super::{Tile, TilePos, neighbourhood};

/// Wider corridors are left alone: the checks grow steeply with width, and a
/// surplus tile matters less.
const WIDEST_TRIMMED: i32 = 4;

const SIDES: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

/// Removes edge tiles from over-wide patches (corridor squares one tile larger
/// than `width`) as far as that is safe. A removal is safe when
///
/// * every nearby corridor tile still lies in a `width`-sized square of floor,
/// * anything `width` tiles wide can still get everywhere it could before, and
/// * no pillar is left standing inside open floor.
///
/// Location floors are never touched. Some patches may survive.
pub(super) fn trim(tiles: &mut BTreeMap<TilePos, Tile>, width: i32) {
    if width > WIDEST_TRIMMED {
        return;
    }
    loop {
        let corridor: Vec<TilePos> = tiles
            .iter()
            .filter(|&(_, &tile)| tile == Tile::Corridor)
            .map(|(&pos, _)| pos)
            .collect();
        let mut removed = false;
        for &corner in &corridor {
            if !over_wide(tiles, corner, width) {
                continue;
            }
            let patch = (0..=width).flat_map(|dy| (0..=width).map(move |dx| corner.offset(dx, dy)));
            for pos in patch {
                if on_edge(tiles, pos) && remove_if_safe(tiles, pos, width) {
                    removed = true;
                    break;
                }
            }
        }
        if !removed {
            break;
        }
    }
}

/// Whether a corridor patch larger than `width` starts at `corner`.
fn over_wide(tiles: &BTreeMap<TilePos, Tile>, corner: TilePos, width: i32) -> bool {
    (0..=width).all(|dy| {
        (0..=width).all(|dx| tiles.get(&corner.offset(dx, dy)) == Some(&Tile::Corridor))
    })
}

/// Whether `pos` touches something that is not floor, diagonals included.
fn on_edge(tiles: &BTreeMap<TilePos, Tile>, pos: TilePos) -> bool {
    neighbourhood(pos, 1).any(|near| !tiles.contains_key(&near))
}

/// Whether the `width`-sized square starting at `corner` is all floor.
fn open_square(tiles: &BTreeMap<TilePos, Tile>, corner: TilePos, width: i32) -> bool {
    (0..width).all(|dy| (0..width).all(|dx| tiles.contains_key(&corner.offset(dx, dy))))
}

/// The corners of all squares of side `width` that include `pos`.
fn corners_covering(pos: TilePos, width: i32) -> impl Iterator<Item = TilePos> {
    (0..width).flat_map(move |dy| (0..width).map(move |dx| pos.offset(-dx, -dy)))
}

fn remove_if_safe(tiles: &mut BTreeMap<TilePos, Tile>, pos: TilePos, width: i32) -> bool {
    // Open squares that are about to be broken.
    let broken: Vec<TilePos> = corners_covering(pos, width)
        .filter(|&corner| open_square(tiles, corner, width))
        .collect();
    let Some(tile) = tiles.remove(&pos) else {
        return false;
    };
    let covered = neighbourhood(pos, width - 1)
        .filter(|near| tiles.get(near) == Some(&Tile::Corridor))
        .all(|near| {
            corners_covering(near, width).any(|corner| open_square(tiles, corner, width))
        });
    if covered && still_joined(tiles, pos, &broken, width) {
        true
    } else {
        tiles.insert(pos, tile);
        false
    }
}

/// Whether the open squares that bordered the broken ones can still reach each
/// other by sliding one tile at a time, without straying far from `pos`.
fn still_joined(
    tiles: &BTreeMap<TilePos, Tile>,
    pos: TilePos,
    broken: &[TilePos],
    width: i32,
) -> bool {
    let reach = 3 * width as u32;
    let open = |corner: TilePos| open_square(tiles, corner, width);
    let mut wanted: HashSet<TilePos> = broken
        .iter()
        .flat_map(|corner| SIDES.map(|(dx, dy)| corner.offset(dx, dy)))
        .filter(|&corner| open(corner))
        .collect();
    let Some(&start) = wanted.iter().next() else {
        return true;
    };
    let mut seen = HashSet::from([start]);
    let mut queue = vec![start];
    wanted.remove(&start);
    while let Some(corner) = queue.pop() {
        for (dx, dy) in SIDES {
            let next = corner.offset(dx, dy);
            let close = next.x.abs_diff(pos.x).max(next.y.abs_diff(pos.y)) <= reach;
            if close && open(next) && seen.insert(next) {
                wanted.remove(&next);
                queue.push(next);
            }
        }
    }
    wanted.is_empty()
}
