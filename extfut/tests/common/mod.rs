//! Shared helpers for steering a player about a map.

// Each test binary uses only some of them.
#![allow(dead_code)]

use std::collections::{HashMap, VecDeque};

use extfut::map::{Map, TilePos};
use extfut::player::{Player, WALK_SPEED};

/// A frame at 60 a second.
pub const FRAME: f32 = 1.0 / 60.0;

/// The shortest way from `start` to `goal`, tile by tile.
pub fn path(map: &Map, start: TilePos, goal: TilePos) -> Option<Vec<TilePos>> {
    let mut came_from = HashMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    while let Some(pos) = queue.pop_front() {
        if pos == goal {
            let mut way = vec![goal];
            while *way.last()? != start {
                way.push(came_from[way.last()?]);
            }
            way.reverse();
            return Some(way);
        }
        for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
            let next = pos.offset(dx, dy);
            if map.is_passable(next) && !came_from.contains_key(&next) {
                came_from.insert(next, pos);
                queue.push_back(next);
            }
        }
    }
    None
}

/// Steers frame by frame until within `near` of the middle of `goal`.
pub fn steer(player: &mut Player, map: &Map, goal: TilePos, near: f32) -> bool {
    for _ in 0..120 {
        let (x, y) = player.position();
        let (dx, dy) = (goal.x as f32 - x, goal.y as f32 - y);
        let distance = dx.hypot(dy);
        if distance <= near {
            return true;
        }
        // Slow down on arrival rather than overshoot.
        let eagerness = (distance / (WALK_SPEED * FRAME)).min(1.0) / distance;
        player.walk(map, dx * eagerness, dy * eagerness, FRAME);
    }
    false
}

/// Walks the player from location to location, panicking if it gets stuck.
pub fn tour(map: &Map, label: &str) {
    let mut player = Player::spawn(map);
    for location in map.locations() {
        let way = path(map, player.tile(), location.anchor())
            .unwrap_or_else(|| panic!("{label}: no way"));
        for tile in way {
            // Loosely followed, so corners get cut and slid around.
            // Swimming is not what this is about.
            player.catch_breath();
            assert!(
                steer(&mut player, map, tile, 0.4),
                "{label}: stuck at {:?} making for {tile:?}",
                player.position()
            );
        }
        assert!(player.fits(map), "{label}");
    }
}
