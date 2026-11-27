use std::collections::HashSet;

use extfut::map::{
    DETOUR_THRESHOLD, MAX_TWIST_NOISE, Map, MapParams, Shape, Tile, TilePos,
};
use extfut::rng::Rng;

const SIDES: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

/// How many tiles can be walked to from `start`.
fn reachable(start: TilePos, is_floor: impl Fn(TilePos) -> bool) -> usize {
    let mut seen = HashSet::from([start]);
    let mut queue = vec![start];
    while let Some(pos) = queue.pop() {
        for (dx, dy) in SIDES {
            let next = pos.offset(dx, dy);
            if is_floor(next) && seen.insert(next) {
                queue.push(next);
            }
        }
    }
    seen.len()
}

#[test]
fn rng_matches_the_splitmix64_reference() {
    assert_eq!(Rng::new(0).next_u64(), 0xE220_A839_7B1D_CDAF);
}

#[test]
fn rng_range_is_inclusive_and_bounded() {
    let mut rng = Rng::new(7);
    let seen: HashSet<i32> = (0..500).map(|_| rng.range(-2, 2)).collect();
    assert_eq!(seen, HashSet::from([-2, -1, 0, 1, 2]));
}

#[test]
fn same_seed_gives_same_map() {
    let params = MapParams::default();
    assert_eq!(Map::generate(42, &params), Map::generate(42, &params));
    assert_ne!(Map::generate(42, &params), Map::generate(43, &params));
}

#[test]
fn every_shape_is_one_connected_piece_containing_its_anchor() {
    let mut rng = Rng::new(1);
    for _ in 0..2000 {
        let shape = Shape::random(&mut rng);
        let anchor = shape.anchor();
        assert!(shape.contains(anchor.x, anchor.y), "{shape:?}");
        let (w, h) = shape.half_extent();
        let total = (-h..=h)
            .flat_map(|y| (-w..=w).map(move |x| (x, y)))
            .filter(|&(x, y)| shape.contains(x, y))
            .count();
        assert_eq!(reachable(anchor, |p| shape.contains(p.x, p.y)), total, "{shape:?}");
    }
}

#[test]
fn all_floor_is_connected() {
    for seed in 0..200 {
        let map = Map::generate(seed, &MapParams::default());
        let start = map.locations()[0].anchor();
        assert_eq!(
            reachable(start, |p| map.tile(p).is_some()),
            map.tiles().count(),
            "seed {seed}"
        );
    }
}

#[test]
fn locations_are_all_placed_and_kept_apart() {
    for seed in 0..100 {
        let map = Map::generate(seed, &MapParams::default());
        assert_eq!(map.locations().len(), 8);
        let mut taken = HashSet::new();
        for location in map.locations() {
            for cell in location.cells() {
                assert_eq!(map.tile(cell), Some(Tile::Room));
                assert!(taken.insert(cell), "overlap at {cell:?}, seed {seed}");
            }
        }
    }
}

#[test]
fn walls_enclose_the_floor() {
    let map = Map::generate(5, &MapParams::default());
    let walls = map.walls();
    for (pos, _) in map.tiles() {
        assert!(!walls.contains(&pos));
        for (dx, dy) in SIDES {
            let next = pos.offset(dx, dy);
            assert!(map.tile(next).is_some() || walls.contains(&next));
        }
    }
}

#[test]
fn twist_noise_reshapes_corridors_only() {
    let calm = MapParams { twisting_percent: 100, twist_noise: 0, ..MapParams::default() };
    let hairy = MapParams { twist_noise: MAX_TWIST_NOISE, ..calm };
    let (mut calm_tiles, mut hairy_tiles) = (0, 0);
    for seed in 0..40 {
        let a = Map::generate(seed, &calm);
        let b = Map::generate(seed, &hairy);
        assert_eq!(a.locations(), b.locations(), "seed {seed}");
        assert_eq!(a.links(), b.links(), "seed {seed}");
        assert_eq!(reachable(b.locations()[0].anchor(), |p| b.tile(p).is_some()), b.tiles().count());
        let corridors = |m: &Map| m.tiles().filter(|&(_, t)| t == Tile::Corridor).count();
        calm_tiles += corridors(&a);
        hairy_tiles += corridors(&b);
    }
    // Wandering routes are longer ones.
    assert!(hairy_tiles > calm_tiles, "{hairy_tiles} <= {calm_tiles}");
}

#[test]
fn detours_lengthen_corridors_beyond_the_threshold() {
    let at = |twist_noise| MapParams { twisting_percent: 100, twist_noise, ..MapParams::default() };
    let (mut threshold, mut highest) = (0, 0);
    for seed in 0..40 {
        let corridors = |params| {
            let map = Map::generate(seed, &params);
            assert_eq!(
                reachable(map.locations()[0].anchor(), |p| map.tile(p).is_some()),
                map.tiles().count(),
                "seed {seed}"
            );
            map.tiles().filter(|&(_, t)| t == Tile::Corridor).count()
        };
        threshold += corridors(at(DETOUR_THRESHOLD));
        highest += corridors(at(MAX_TWIST_NOISE));
    }
    // At least a quarter longer overall.
    assert!(highest * 4 > threshold * 5, "{highest} vs {threshold}");
}

#[test]
fn corridors_are_never_narrower_than_asked() {
    for (width, twist_noise) in [1, 2, 3].into_iter().flat_map(|w| [(w, 30), (w, MAX_TWIST_NOISE)]) {
        for seed in 0..20 {
            let params = MapParams { corridor_width: width, twist_noise, ..MapParams::default() };
            let map = Map::generate(seed, &params);
            let floor = |p| map.tile(p).is_some();
            for (pos, _) in map.tiles().filter(|&(_, t)| t == Tile::Corridor) {
                // Each corridor tile lies in some full width-by-width square.
                let covered = (0..width).any(|oy| {
                    (0..width).any(|ox| {
                        (0..width).all(|dy| {
                            (0..width).all(|dx| floor(pos.offset(dx - ox, dy - oy)))
                        })
                    })
                });
                assert!(covered, "thin corridor at {pos:?}, seed {seed}, width {width}");
            }
        }
    }
}

#[test]
fn over_wide_corridor_patches_are_rare() {
    for twist_noise in [30, MAX_TWIST_NOISE] {
        let params = MapParams { twisting_percent: 100, twist_noise, ..MapParams::default() };
        let mut patches = 0;
        for seed in 0..40 {
            let map = Map::generate(seed, &params);
            patches += map
                .tiles()
                .filter(|&(corner, _)| {
                    (0..3).all(|dy| {
                        (0..3).all(|dx| map.tile(corner.offset(dx, dy)) == Some(Tile::Corridor))
                    })
                })
                .count();
        }
        // The odd wider pocket is fine: less than one every other map.
        assert!(patches < 20, "{patches} patches at noise {twist_noise}");
    }
}

#[test]
fn more_pockets_survive_at_higher_percentages() {
    let patches = |pocket_percent| {
        let params = MapParams {
            twisting_percent: 100,
            twist_noise: MAX_TWIST_NOISE,
            pocket_percent,
            ..MapParams::default()
        };
        (0..40)
            .map(|seed| {
                let map = Map::generate(seed, &params);
                assert_eq!(map, Map::generate(seed, &params));
                assert_eq!(
                    reachable(map.locations()[0].anchor(), |p| map.tile(p).is_some()),
                    map.tiles().count(),
                    "seed {seed}"
                );
                map.tiles()
                    .filter(|&(corner, _)| {
                        (0..3).all(|dy| {
                            (0..3).all(|dx| {
                                map.tile(corner.offset(dx, dy)) == Some(Tile::Corridor)
                            })
                        })
                    })
                    .count()
            })
            .sum::<usize>()
    };
    let (none, half, all) = (patches(0), patches(50), patches(100));
    assert!(none < half && half < all, "{none}, {half}, {all}");
}

/// A body as wide as the corridors can walk between all locations.
#[test]
fn full_width_passage_joins_all_locations() {
    for (width, twist_noise, pocket_percent) in [1, 2, 3]
        .into_iter()
        .flat_map(|w| [(w, 30, 0), (w, MAX_TWIST_NOISE, 0), (w, MAX_TWIST_NOISE, 50)])
    {
        for seed in 0..20 {
            let params = MapParams {
                corridor_width: width,
                twist_noise,
                pocket_percent,
                ..MapParams::default()
            };
            let map = Map::generate(seed, &params);
            // Positions are the lowest corner of the body.
            let fits = |p: TilePos| {
                (0..width).all(|dy| (0..width).all(|dx| map.tile(p.offset(dx, dy)).is_some()))
            };
            let mut seen = HashSet::new();
            let mut queue = Vec::new();
            let start = map.locations()[0].anchor();
            seen.insert(start);
            queue.push(start);
            assert!(fits(start));
            while let Some(pos) = queue.pop() {
                for (dx, dy) in SIDES {
                    let next = pos.offset(dx, dy);
                    if fits(next) && seen.insert(next) {
                        queue.push(next);
                    }
                }
            }
            for location in map.locations() {
                let anchor = location.anchor();
                let arrived = (0..width).any(|dy| {
                    (0..width).any(|dx| seen.contains(&anchor.offset(-dx, -dy)))
                });
                assert!(arrived, "cut off {location:?}, seed {seed}, width {width}");
            }
        }
    }
}

#[test]
fn extreme_parameters_still_work() {
    let lone = Map::generate(3, &MapParams { locations: 0, ..MapParams::default() });
    assert_eq!(lone.locations().len(), 1);
    assert!(lone.links().is_empty());

    let crowd = MapParams { locations: 1000, corridor_width: 0, ..MapParams::default() };
    let big = Map::generate(3, &crowd);
    assert_eq!(big.locations().len(), 64);
    let start = big.locations()[0].anchor();
    assert_eq!(reachable(start, |p| big.tile(p).is_some()), big.tiles().count());

    // Very wide, very noisy corridors between few and many locations.
    for (seed, locations, corridor_width) in
        (0..30).flat_map(|s| [(s, 2, 6), (s, 8, 6), (s, 2, 50)])
    {
        let params = MapParams {
            locations,
            corridor_width,
            twisting_percent: 100,
            twist_noise: u32::MAX,
            ..MapParams::default()
        };
        let map = Map::generate(seed, &params);
        let start = map.locations()[0].anchor();
        assert_eq!(reachable(start, |p| map.tile(p).is_some()), map.tiles().count());
    }
}

/// Run with `cargo test -p extfut --test map_test -- --nocapture show` to look.
#[test]
fn show_a_map() {
    let text = Map::generate(1, &MapParams::default()).to_ascii();
    assert!(text.contains('.') && text.contains('=') && text.contains('#'));
    println!("{text}");
}
