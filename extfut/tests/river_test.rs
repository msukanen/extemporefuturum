use std::collections::HashSet;

use extfut::map::{
    CollapseParams, Cover, DEFAULT_FLOOD_WARNING_MS, Map, MapParams, RiverParams, TilePos,
};

fn with_river(width: i32, wet_margin: i32) -> MapParams {
    MapParams {
        river: RiverParams { chance_percent: 100, width, wet_margin },
        ..MapParams::default()
    }
}

fn water(map: &Map) -> HashSet<TilePos> {
    map.covers().filter(|&(_, c)| c.is_water()).map(|(p, _)| p).collect()
}

fn around(pos: TilePos, radius: i32) -> impl Iterator<Item = TilePos> {
    (-radius..=radius)
        .flat_map(move |dy| (-radius..=radius).map(move |dx| pos.offset(dx, dy)))
}

/// Whether every passable tile can be reached from the first location.
fn all_joined(map: &Map) -> bool {
    let total: HashSet<TilePos> = map
        .tiles()
        .map(|(p, _)| p)
        .chain(water(map))
        .collect();
    let start = map.locations()[0].anchor();
    let mut seen = HashSet::from([start]);
    let mut queue = vec![start];
    while let Some(pos) = queue.pop() {
        for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let next = pos.offset(dx, dy);
            if map.is_passable(next) && seen.insert(next) {
                queue.push(next);
            }
        }
    }
    seen == total
}

#[test]
fn there_is_no_river_unless_asked_for() {
    for seed in 0..20 {
        assert_eq!(Map::generate(seed, &MapParams::default()).covers().count(), 0);
    }
}

#[test]
fn a_river_leaves_the_base_map_alone() {
    for seed in 0..40 {
        let dry = Map::generate(seed, &MapParams::default());
        let wet = Map::generate(seed, &with_river(4, 2));
        assert_eq!(dry.locations(), wet.locations());
        assert_eq!(dry.links(), wet.links());
        assert!(dry.tiles().eq(wet.tiles()), "seed {seed}");
        assert_eq!(wet, Map::generate(seed, &with_river(4, 2)));
    }
}

#[test]
fn rivers_cross_the_map_and_break_into_it() {
    for seed in 0..100 {
        let dry = Map::generate(seed, &MapParams::default());
        let map = Map::generate(seed, &with_river(4, 2));
        let water = water(&map);
        assert!(
            water.iter().any(|&p| dry.tile(p).is_some()),
            "misses every place, seed {seed}"
        );
        // It reaches past two opposite sides of the base map.
        let (min, max) = dry.bounds();
        let across = water.iter().any(|p| p.x < min.x) && water.iter().any(|p| p.x > max.x);
        let down = water.iter().any(|p| p.y < min.y) && water.iter().any(|p| p.y > max.y);
        assert!(across || down, "seed {seed}");
        assert!(all_joined(&map), "seed {seed}");
    }
}

#[test]
fn deep_water_is_surrounded_by_water() {
    for seed in 0..30 {
        let map = Map::generate(seed, &with_river(5, 1));
        let water = water(&map);
        for (pos, cover) in map.covers().filter(|(_, c)| c.is_water()) {
            let enclosed = around(pos, 1).all(|p| water.contains(&p));
            assert_eq!(cover == Cover::Deep, enclosed, "{pos:?}, seed {seed}");
        }
        assert!(map.covers().any(|(_, c)| c == Cover::Deep));
    }
    // A narrow stream can be waded all the way.
    let narrow = Map::generate(1, &with_river(1, 1));
    assert!(narrow.covers().any(|(_, c)| c == Cover::Shallow));
}

#[test]
fn wet_floor_lies_close_to_water() {
    for seed in 0..30 {
        for margin in [0, 1, 3] {
            let map = Map::generate(seed, &with_river(4, margin));
            let water = water(&map);
            let wet: Vec<TilePos> = map
                .covers()
                .filter(|&(_, c)| c == Cover::Wet)
                .map(|(p, _)| p)
                .collect();
            assert_eq!(wet.is_empty(), margin == 0, "margin {margin}, seed {seed}");
            for pos in wet {
                assert!(map.tile(pos).is_some());
                assert!(around(pos, margin).any(|p| water.contains(&p)));
            }
        }
    }
}

#[test]
fn walls_stay_out_of_the_water() {
    let map = Map::generate(9, &with_river(4, 2));
    let walls = map.walls();
    for pos in water(&map) {
        assert!(!walls.contains(&pos));
        for next in around(pos, 1) {
            assert!(map.is_passable(next) || walls.contains(&next));
        }
    }
}

#[test]
fn river_chance_decides_per_map() {
    let mut params = with_river(4, 2);
    params.river.chance_percent = 50;
    let flooded = (0..100)
        .filter(|&seed| Map::generate(seed, &params).covers().count() > 0)
        .count();
    assert!((25..=75).contains(&flooded), "{flooded} of 100");
}

#[test]
fn a_river_can_burst_in_later_and_rivers_add_up() {
    let mut map = Map::generate(4, &MapParams::default());
    let params = RiverParams::default();
    map.add_river(1, &params);
    let first = water(&map);
    assert!(!first.is_empty());
    map.add_river(2, &params);
    let both = water(&map);
    assert!(both.is_superset(&first) && both.len() > first.len());
    assert!(all_joined(&map));
}

#[test]
fn a_warned_river_waits_before_breaking_in() {
    for seed in 0..20 {
        let mut map = Map::generate(seed, &MapParams::default());
        let mut at_once = map.clone();
        at_once.add_river(seed, &RiverParams::default());

        let zone: HashSet<TilePos> = map
            .threaten_river(seed, &RiverParams::default(), DEFAULT_FLOOD_WARNING_MS)
            .expect("somewhere to flow")
            .tiles()
            .iter()
            .copied()
            .collect();
        assert_eq!(zone, water(&at_once), "seed {seed}");
        assert!(map.tick(DEFAULT_FLOOD_WARNING_MS - 1).is_empty());
        assert_eq!(map.river_threats()[0].remaining_ms(), 1);
        assert_eq!(map.covers().count(), 0);

        let arrived = map.tick(1);
        assert_eq!(arrived.water.iter().copied().collect::<HashSet<_>>(), zone);
        assert!(arrived.rocks.is_empty());
        assert_eq!(map, at_once, "seed {seed}");
        assert!(map.tick(u32::MAX).is_empty());
    }
}

#[test]
fn only_newly_flooded_tiles_are_reported() {
    let mut map = Map::generate(6, &MapParams::default());
    let params = RiverParams::default();
    map.add_river(1, &params);
    let first = water(&map);
    assert!(map.threaten_river(1, &params, 100).is_none(), "already flooded");

    let zone = map.threaten_river(2, &params, 0).expect("new ground").tiles().to_vec();
    assert!(zone.iter().all(|p| !first.contains(p)));
    let arrived: HashSet<TilePos> = map.tick(0).water.into_iter().collect();
    assert_eq!(arrived, zone.into_iter().collect());
    assert!(all_joined(&map));
}

#[test]
fn rocks_never_land_in_a_river_that_arrives_first_or_together() {
    for seed in 0..30 {
        for (river_ms, rocks_ms) in [(100, 100), (50, 100)] {
            let mut map = Map::generate(seed, &MapParams::default());
            map.threaten_river(seed, &RiverParams { width: 12, ..Default::default() }, river_ms);
            for call in 0..6 {
                map.threaten_collapse(call, &CollapseParams::default(), None, rocks_ms);
            }
            for _ in 0..2 {
                for pos in map.tick(50).rocks {
                    assert!(!map.cover(pos).is_some_and(|c| c.is_water()), "seed {seed}");
                }
            }
            assert!(
                map.rubble_tiles()
                    .all(|(p, _)| !map.cover(p).is_some_and(|c| c.is_water()))
            );
        }
    }
}

#[test]
fn extreme_river_parameters_still_work() {
    for (locations, width, wet_margin) in [(1, 100, 100), (1, -5, -5), (64, 12, 6)] {
        let params = MapParams { locations, ..with_river(width, wet_margin) };
        for seed in 0..5 {
            assert!(all_joined(&Map::generate(seed, &params)), "seed {seed}");
        }
    }
}

/// Run with `cargo test -p extfut --test river_test -- --nocapture show` to look.
#[test]
fn show_a_river() {
    let text = Map::generate(1, &with_river(4, 2)).to_ascii();
    assert!(text.contains('~') && text.contains('-') && text.contains(','));
    println!("{text}");
}
