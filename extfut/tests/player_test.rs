mod common;

use extfut::map::{CollapseParams, Cover, Map, MapParams, RiverParams, TilePos};
use extfut::player::{PLAYER_RADIUS, Player, WALK_SPEED};
use extfut::rng::Rng;

fn messy() -> MapParams {
    MapParams {
        twist_noise: 80,
        river: RiverParams { chance_percent: 100, ..RiverParams::default() },
        collapses: CollapseParams { count: 6, ..CollapseParams::default() },
        ..MapParams::default()
    }
}

/// Whether the tile and all those around it are passable.
fn open_ground(map: &Map, pos: TilePos) -> bool {
    (-1..=1).all(|dy| (-1..=1).all(|dx| map.is_passable(pos.offset(dx, dy))))
}

fn moved(from: &Player, to: &Player) -> f32 {
    let (a, b) = (from.position(), to.position());
    (b.0 - a.0).hypot(b.1 - a.1)
}

#[test]
fn the_player_starts_on_dry_floor_at_the_way_in() {
    for seed in 0..100 {
        let map = Map::generate(seed, &messy());
        let player = Player::spawn(&map);
        assert!(player.fits(&map), "seed {seed}");
        assert!(map.locations()[0].cells().any(|cell| cell == player.tile()), "seed {seed}");
        let cells = || map.locations()[0].cells();
        if cells().any(|cell| map.cover(cell).is_none()) {
            assert_eq!(map.cover(player.tile()), None, "seed {seed}");
        } else if cells().any(|cell| map.cover(cell) == Some(Cover::Wet)) {
            assert_eq!(map.cover(player.tile()), Some(Cover::Wet), "seed {seed}");
        }
    }
}

#[test]
fn no_amount_of_wandering_leaves_open_ground() {
    for seed in 0..40 {
        let map = Map::generate(seed, &messy());
        let mut player = Player::spawn(&map);
        let mut rng = Rng::new(seed);
        for _ in 0..200 {
            let (dx, dy) = (rng.range(-1, 1) as f32, rng.range(-1, 1) as f32);
            // Now and then a long hitch between frames.
            let seconds = if rng.chance(5) { 1.0 } else { 0.1 };
            player.walk(&map, dx, dy, seconds);
            assert!(player.fits(&map), "seed {seed} at {:?}", player.position());
        }
    }
}

#[test]
fn walking_into_a_wall_stops_at_it() {
    for seed in 0..40 {
        let map = Map::generate(seed, &MapParams::default());
        let mut player = Player::spawn(&map);
        player.walk(&map, -1.0, 0.0, 60.0);
        let (x, y) = player.position();
        let ahead = TilePos::new((x - PLAYER_RADIUS - 0.01).round() as i32, y.round() as i32);
        assert!(!map.is_passable(ahead), "seed {seed} stopped short at {x}, {y}");
        player.walk(&map, -1.0, 0.0, 1.0);
        assert!((player.position().0 - x).abs() < 0.01, "seed {seed}");
    }
}

#[test]
fn diagonals_are_no_faster() {
    let map = Map::generate(3, &MapParams::default());
    let start = Player::at(map.entrance());
    assert!(open_ground(&map, start.tile()));
    for (dx, dy) in [(1.0, 0.0), (1.0, 1.0), (-1.0, 1.0), (5.0, -5.0)] {
        let mut player = start.clone();
        player.walk(&map, dx, dy, 0.1);
        assert!((moved(&start, &player) - WALK_SPEED * 0.1).abs() < 0.001);
    }
    // Half a push goes half as far.
    let mut player = start.clone();
    player.walk(&map, 0.5, 0.0, 0.1);
    assert!((moved(&start, &player) - WALK_SPEED * 0.05).abs() < 0.001);
}

#[test]
fn water_slows_the_player_the_more_the_deeper() {
    let mut paces: Vec<(Option<Cover>, f32)> = Vec::new();
    for wanted in [None, Some(Cover::Wet), Some(Cover::Shallow), Some(Cover::Deep)] {
        let (map, spot) = (0..200)
            .find_map(|seed| {
                let river = RiverParams { chance_percent: 100, width: 8, wet_margin: 4 };
                let params = MapParams { river, ..MapParams::default() };
                let map = Map::generate(seed, &params);
                let spot = map
                    .tiles()
                    .map(|(pos, _)| pos)
                    .chain(map.covers().map(|(pos, _)| pos))
                    .find(|&pos| map.cover(pos) == wanted && open_ground(&map, pos))?;
                Some((map, spot))
            })
            .expect("no open ground of this kind");
        let start = Player::at(spot);
        let mut player = start.clone();
        player.walk(&map, 1.0, 0.0, 0.05);
        let pace = player.pace(&map);
        assert!((moved(&start, &player) - WALK_SPEED * pace * 0.05).abs() < 0.001, "{wanted:?}");
        paces.push((wanted, pace));
    }
    assert_eq!(paces[0].1, 1.0);
    assert!(paces.windows(2).all(|pair| pair[0].1 > pair[1].1), "{paces:?}");
}

#[test]
fn walls_can_be_slid_along() {
    let mut tried = 0;
    for seed in 0..60 {
        let map = Map::generate(seed, &MapParams::default());
        // A stretch of straight wall with open floor east of it.
        let spot = map.tiles().map(|(pos, _)| pos).find(|&pos| {
            (0..5).all(|dy| {
                map.is_passable(pos.offset(0, dy))
                    && map.is_passable(pos.offset(1, dy))
                    && !map.is_passable(pos.offset(-1, dy))
            })
        });
        let Some(spot) = spot else {
            continue;
        };
        tried += 1;
        let mut player = Player::at(spot);
        // Into the wall and down along it, for about three tiles of progress.
        let seconds = 3.0 / (WALK_SPEED * std::f32::consts::FRAC_1_SQRT_2);
        player.walk(&map, -1.0, 1.0, seconds);
        let (x, y) = player.position();
        let against = spot.x as f32 - 0.5 + PLAYER_RADIUS;
        assert!((x - against).abs() < 0.01, "seed {seed}: x {x}");
        assert!((y - spot.y as f32 - 3.0).abs() < 0.2, "seed {seed}: y {y}");
    }
    assert!(tried >= 10, "only {tried} walls found");
}

#[test]
fn every_location_can_be_walked_to() {
    for width in 1..=3 {
        for seed in 0..40 {
            let params = MapParams {
                corridor_width: width,
                twist_noise: 120,
                river: RiverParams { chance_percent: 100, ..RiverParams::default() },
                ..MapParams::default()
            };
            let map = Map::generate(seed, &params);
            common::tour(&map, &format!("seed {seed} width {width}"));
        }
    }
}

#[test]
fn falling_rocks_push_the_player_out_of_the_way() {
    let mut caught = 0;
    for seed in 0..60 {
        let mut map = Map::generate(seed, &MapParams::default());
        let params = CollapseParams::default();
        let Some(threat) = map.threaten_collapse(seed, &params, None, 1000) else {
            continue;
        };
        for tile in threat.tiles().to_vec() {
            let mut map = map.clone();
            let mut player = Player::at(tile);
            assert!(!player.get_clear(&map), "nothing has fallen yet");
            let fallen = map.tick(1000).rocks;
            assert!(fallen.iter().any(|&pos| player.overlaps(pos)));
            assert!(player.get_clear(&map), "seed {seed}");
            assert!(player.fits(&map), "seed {seed} at {:?}", player.position());
            assert!(!player.get_clear(&map));
            caught += 1;
        }
    }
    assert!(caught > 50, "{caught}");
}

#[test]
fn digging_reaches_only_close_by() {
    let player = Player::at(TilePos::new(0, 0));
    for near in [(1, 0), (0, -1), (1, 1)] {
        assert!(player.can_reach(TilePos::new(near.0, near.1)), "{near:?}");
    }
    // Nothing beyond a whole tile in between.
    for far in [(2, 0), (0, -2), (2, 1), (5, 5)] {
        assert!(!player.can_reach(TilePos::new(far.0, far.1)), "{far:?}");
    }
}
