use extfut::map::{
    CollapseParams, DEFAULT_WARNING_MS, Dig, Map, MapParams, RiverParams, Tile, TilePos,
};

fn with_collapses(count: u32, may_cut_off: bool) -> MapParams {
    MapParams {
        collapses: CollapseParams { count, may_cut_off, ..CollapseParams::default() },
        ..MapParams::default()
    }
}

fn with_river(mut params: MapParams) -> MapParams {
    params.river = RiverParams { chance_percent: 100, ..RiverParams::default() };
    params
}

/// Digs until nothing is left.
fn clear_all(map: &mut Map) {
    let rubble: Vec<TilePos> = map.rubble_tiles().map(|(p, _)| p).collect();
    for pos in rubble {
        assert_eq!(map.dig(pos, u32::MAX), Some(Dig::Cleared));
    }
}

#[test]
fn there_are_no_collapses_unless_asked_for() {
    for seed in 0..20 {
        let map = Map::generate(seed, &MapParams::default());
        assert_eq!(map.rubble_tiles().count(), 0);
    }
}

#[test]
fn collapses_only_add_rubble() {
    for seed in 0..30 {
        let clean_params = with_river(MapParams::default());
        let buried_params = with_river(with_collapses(5, true));
        let clean = Map::generate(seed, &clean_params);
        let mut buried = Map::generate(seed, &buried_params);
        assert_eq!(buried, Map::generate(seed, &buried_params), "seed {seed}");
        assert!(clean.tiles().eq(buried.tiles()));
        assert!(clean.covers().eq(buried.covers()));
        assert_eq!(clean.walls(), buried.walls());
        // Dug out completely, it is the clean map again.
        clear_all(&mut buried);
        assert_eq!(clean, buried, "seed {seed}");
    }
}

#[test]
fn rubble_lies_on_dry_floor_away_from_the_way_in() {
    for seed in 0..60 {
        let map = Map::generate(seed, &with_river(with_collapses(8, true)));
        let entrance: Vec<TilePos> = map.locations()[0].cells().collect();
        for (pos, effort) in map.rubble_tiles() {
            assert_eq!(effort, 3);
            assert!(map.tile(pos).is_some(), "seed {seed}");
            assert!(!map.cover(pos).is_some_and(|c| c.is_water()), "seed {seed}");
            assert!(!entrance.contains(&pos), "seed {seed}");
            assert!(map.locations().iter().all(|l| l.anchor() != pos));
            assert!(!map.is_passable(pos));
            assert!(!map.walls().contains(&pos));
        }
    }
}

#[test]
fn by_default_nothing_gets_cut_off() {
    let mut placed = 0;
    for seed in 0..100 {
        for params in [with_collapses(6, false), with_river(with_collapses(6, false))] {
            let map = Map::generate(seed, &params);
            let mut open = map.clone();
            clear_all(&mut open);
            let reachable = map.reachable();
            for pos in open.reachable() {
                assert!(
                    reachable.contains(&pos) || map.rubble(pos).is_some(),
                    "{pos:?} sealed off, seed {seed}"
                );
            }
            assert!(map.reachable_locations().iter().all(|&r| r), "seed {seed}");
            placed += map.rubble_tiles().count();
        }
    }
    assert!(placed > 0);
}

#[test]
fn collapses_allowed_to_cut_off_do_block_places() {
    let (mut cut_off, mut across_allowed, mut across_careful) = (0, 0, 0);
    let across = |map: &Map| {
        map.rubble_tiles()
            .filter(|&(pos, _)| map.tile(pos) == Some(Tile::Corridor))
            .count()
    };
    for seed in 0..100 {
        let mut map = Map::generate(seed, &with_collapses(4, true));
        across_allowed += across(&map);
        across_careful += across(&Map::generate(seed, &with_collapses(4, false)));
        if map.reachable_locations().contains(&false) {
            cut_off += 1;
            clear_all(&mut map);
            assert!(map.reachable_locations().iter().all(|&r| r), "seed {seed}");
        }
    }
    assert!(cut_off > 50, "only {cut_off} maps");
    // Careful collapses can only block corridors that have a way around.
    assert!(across_careful > 0);
    assert!(across_allowed > across_careful, "{across_allowed} vs {across_careful}");
}

#[test]
fn digging_wears_rubble_down() {
    let mut map = Map::generate(2, &with_collapses(3, true));
    let (pos, _) = map.rubble_tiles().next().expect("some rubble");
    assert_eq!(map.dig(pos, 0), Some(Dig::Remaining(3)));
    assert_eq!(map.dig(pos, 2), Some(Dig::Remaining(1)));
    assert!(!map.is_passable(pos));
    assert_eq!(map.dig(pos, 2), Some(Dig::Cleared));
    assert!(map.is_passable(pos));
    assert_eq!(map.dig(pos, 1), None);
    assert_eq!(map.dig(TilePos::new(9999, 9999), 1), None);
}

#[test]
fn collapses_can_happen_later() {
    let mut map = Map::generate(11, &MapParams::default());
    let params = CollapseParams { count: 2, may_cut_off: true, ..CollapseParams::default() };
    assert_eq!(map.add_collapses(1, &params), 2);
    let first = map.rubble_tiles().count();
    assert!(map.add_collapses(2, &params) > 0);
    assert!(map.rubble_tiles().count() > first);

    // A river bursting in afterwards washes away what lies in its path.
    map.add_river(3, &RiverParams::default());
    for (pos, _) in map.rubble_tiles() {
        assert!(!map.cover(pos).is_some_and(|c| c.is_water()));
    }
}

fn careful() -> CollapseParams {
    CollapseParams::default()
}

#[test]
fn a_warned_collapse_waits_before_falling() {
    let mut map = Map::generate(3, &MapParams::default());
    let zone = map
        .threaten_collapse(1, &careful(), None, DEFAULT_WARNING_MS)
        .expect("a spot")
        .tiles()
        .to_vec();
    assert!(!zone.is_empty());

    // Nothing falls early, and the danger zone stays walkable meanwhile.
    assert!(map.tick(0).is_empty());
    assert!(map.tick(DEFAULT_WARNING_MS - 1).is_empty());
    assert_eq!(map.threats()[0].remaining_ms(), 1);
    assert_eq!(map.threats()[0].warning_ms(), DEFAULT_WARNING_MS);
    assert!(zone.iter().all(|&p| map.is_passable(p)));
    assert_eq!(map.rubble_tiles().count(), 0);

    let mut fallen = map.tick(1).rocks;
    fallen.sort();
    let mut expected = zone.clone();
    expected.sort();
    assert_eq!(fallen, expected);
    assert!(map.threats().is_empty());
    assert!(zone.iter().all(|&p| map.rubble(p) == Some(3)));
    assert!(map.tick(u32::MAX).is_empty());
}

#[test]
fn a_trap_falls_on_the_next_tick() {
    let mut map = Map::generate(3, &MapParams::default());
    assert!(map.threaten_collapse(1, &careful(), None, 0).is_some());
    assert_eq!(map.rubble_tiles().count(), 0);
    assert!(!map.tick(0).rocks.is_empty());
    assert!(map.rubble_tiles().count() > 0);
}

#[test]
fn a_collapse_can_be_aimed() {
    for seed in 0..30 {
        let mut map = Map::generate(seed, &MapParams::default());
        let target = map.locations()[3].anchor();
        let Some(threat) = map.threaten_collapse(seed, &careful(), Some((target, 8)), 100) else {
            continue;
        };
        // A spot starts within the radius and spreads only a little beyond.
        let near = threat.tiles().iter().all(|p| {
            p.x.abs_diff(target.x).max(p.y.abs_diff(target.y)) <= 8 + 4
        });
        assert!(near, "seed {seed}");
    }
    let mut map = Map::generate(1, &MapParams::default());
    let nowhere = TilePos::new(5000, 5000);
    assert!(map.threaten_collapse(1, &careful(), Some((nowhere, 3)), 100).is_none());
    assert!(map.threats().is_empty());
}

#[test]
fn pending_collapses_are_judged_together() {
    for seed in 0..40 {
        let mut map = Map::generate(seed, &MapParams::default());
        let open = map.reachable();
        for call in 0..5 {
            map.threaten_collapse(seed * 100 + call, &careful(), None, 1000 + call as u32);
        }
        // Setting off more at once must reckon with those still in the air.
        map.add_collapses(seed, &CollapseParams { count: 3, ..careful() });
        map.tick(u32::MAX);
        let reachable = map.reachable();
        for pos in open {
            assert!(
                reachable.contains(&pos) || map.rubble(pos).is_some(),
                "{pos:?} sealed off, seed {seed}"
            );
        }
        assert!(map.reachable_locations().iter().all(|&r| r), "seed {seed}");
    }
}

#[test]
fn a_river_washes_away_part_of_a_pending_collapse() {
    for seed in 0..30 {
        let mut map = Map::generate(seed, &MapParams::default());
        for call in 0..6 {
            map.threaten_collapse(call, &careful(), None, 500);
        }
        map.add_river(seed, &RiverParams { width: 12, ..RiverParams::default() });
        for threat in map.threats() {
            assert!(!threat.tiles().is_empty());
        }
        for pos in map.tick(500).rocks {
            assert!(!map.cover(pos).is_some_and(|c| c.is_water()), "seed {seed}");
        }
    }
}

#[test]
fn extreme_collapse_parameters_still_work() {
    for (locations, corridor_width, depth, effort) in [(1, 1, -4, 0), (8, 6, 100, 9), (64, 2, 3, 1)]
    {
        let params = MapParams {
            locations,
            corridor_width,
            collapses: CollapseParams { count: 50, depth, effort, may_cut_off: false },
            ..MapParams::default()
        };
        let map = Map::generate(5, &params);
        assert!(map.reachable_locations().iter().all(|&r| r));
        assert!(map.rubble_tiles().all(|(_, e)| e >= 1));
    }
}

/// Run with `cargo test -p extfut --test collapse_test -- --nocapture show`.
#[test]
fn show_a_collapse() {
    let text = Map::generate(1, &with_collapses(4, true)).to_ascii();
    assert!(text.contains('%'));
    println!("{text}");
}

/// Prints how many collapses find a spot.
#[test]
fn report_how_many_fit() {
    for (label, params) in [
        ("careful, dry", with_collapses(4, false)),
        ("careful, river", with_river(with_collapses(4, false))),
        ("may cut off, dry", with_collapses(4, true)),
    ] {
        let (mut placed, mut across, mut cut) = (0, 0, 0);
        let started = std::time::Instant::now();
        for seed in 0..100 {
            let mut map = Map::generate(seed, &MapParams { collapses: Default::default(), ..params });
            placed += map.add_collapses(seed, &params.collapses);
            across += u32::from(
                map.rubble_tiles()
                    .any(|(pos, _)| map.tile(pos) == Some(Tile::Corridor)),
            );
            cut += u32::from(map.reachable_locations().contains(&false));
        }
        println!(
            "{label}: {placed} of 400 placed, {across} maps with a corridor blocked, \
             {cut} with places cut off, {:?}",
            started.elapsed()
        );
    }
}
