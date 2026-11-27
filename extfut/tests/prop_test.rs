mod common;

use std::collections::{HashMap, HashSet};

use extfut::map::{
    CollapseParams, Map, MapParams, PropKind, PropParams, RiverParams, Tile, TilePos,
};

fn with_props(count: u32, width: i32) -> MapParams {
    MapParams {
        corridor_width: width,
        river: RiverParams { chance_percent: 100, ..RiverParams::default() },
        props: PropParams { count },
        ..MapParams::default()
    }
}

#[test]
fn there_are_no_props_unless_asked_for() {
    for seed in 0..20 {
        let map = Map::generate(seed, &MapParams::default());
        assert!(map.props().is_empty());
    }
}

#[test]
fn props_leave_the_ground_under_them_alone() {
    for seed in 0..30 {
        let bare = Map::generate(seed, &with_props(0, 2));
        let furnished = Map::generate(seed, &with_props(20, 2));
        assert_eq!(furnished, Map::generate(seed, &with_props(20, 2)), "seed {seed}");
        assert!(bare.tiles().eq(furnished.tiles()));
        assert!(bare.covers().eq(furnished.covers()));
        assert_eq!(bare.walls(), furnished.walls());
    }
}

#[test]
fn props_stand_apart_on_dry_location_floor() {
    let mut kinds = HashMap::<_, u32>::new();
    for seed in 0..60 {
        let map = Map::generate(seed, &with_props(30, 2));
        let mut taken: HashSet<TilePos> = HashSet::new();
        for prop in map.props() {
            *kinds.entry(format!("{:?}", prop.kind)).or_default() += 1;
            let tiles: Vec<TilePos> = prop.tiles().collect();
            assert_eq!(tiles.len() as i32, prop.width * prop.depth);
            for &pos in &tiles {
                assert_eq!(map.tile(pos), Some(Tile::Room), "seed {seed}");
                assert!(!map.cover(pos).is_some_and(|c| c.is_water()), "seed {seed}");
                assert!(map.has_prop(pos) && !map.is_passable(pos));
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        assert!(!taken.contains(&pos.offset(dx, dy)), "seed {seed}");
                    }
                }
                for location in map.locations() {
                    let anchor = location.anchor();
                    assert!(pos.x.abs_diff(anchor.x).max(pos.y.abs_diff(anchor.y)) > 1);
                }
            }
            taken.extend(tiles);
        }
    }
    for kind in [PropKind::Pillar, PropKind::Statue, PropKind::Boulder, PropKind::Shelf] {
        assert!(kinds[&format!("{kind:?}")] > 20, "{kinds:?}");
    }
}

#[test]
fn props_cut_nothing_off() {
    for width in 1..=4 {
        for seed in 0..40 {
            let bare = Map::generate(seed, &with_props(0, width));
            let furnished = Map::generate(seed, &with_props(60, width));
            assert!(!furnished.props().is_empty());
            assert_eq!(
                furnished.reachable_locations(),
                bare.reachable_locations(),
                "seed {seed} width {width}"
            );
            let lost: Vec<TilePos> = bare
                .reachable()
                .difference(&furnished.reachable())
                .copied()
                .filter(|&pos| !furnished.has_prop(pos))
                .collect();
            assert!(lost.is_empty(), "seed {seed} width {width}: {lost:?}");
        }
    }
}

#[test]
fn a_furnished_map_can_still_be_walked_around() {
    for width in 1..=3 {
        for seed in 0..25 {
            let map = Map::generate(seed, &with_props(60, width));
            common::tour(&map, &format!("seed {seed} width {width}"));
        }
    }
}

#[test]
fn collapses_stay_off_props_and_still_cut_nothing_off() {
    for seed in 0..40 {
        let mut params = with_props(40, 2);
        let furnished = Map::generate(seed, &params);
        params.collapses = CollapseParams { count: 8, ..CollapseParams::default() };
        let mut map = Map::generate(seed, &params);
        assert_eq!(map.props(), furnished.props());
        // More of them later on, aimed anywhere.
        for number in 0..4 {
            map.threaten_collapse(number, &params.collapses, None, 0);
            map.tick(1);
        }
        assert!(map.rubble_tiles().all(|(pos, _)| !map.has_prop(pos)), "seed {seed}");
        assert_eq!(map.reachable_locations(), furnished.reachable_locations(), "seed {seed}");
    }
}

#[test]
fn a_flood_leaves_props_standing() {
    for seed in 0..20 {
        let params = MapParams { props: PropParams { count: 30 }, ..MapParams::default() };
        let mut map = Map::generate(seed, &params);
        let props = map.props().to_vec();
        map.add_river(seed, &RiverParams { width: 8, ..RiverParams::default() });
        assert_eq!(map.props(), props);
        assert!(props.iter().flat_map(|p| p.tiles()).all(|pos| !map.is_passable(pos)));
    }
}

#[test]
fn show_some_props() {
    let map = Map::generate(1, &with_props(20, 2));
    println!("{}", map.to_ascii());
}
