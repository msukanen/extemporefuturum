use extfut::hoard::{
    HOARD_COINS, HOARD_EFFORT, HOARDS_APART, Hoards, MAX_HOARDS, Unearthing, direction_to,
};
use extfut::item::{Category, TREASURE_MAP};
use extfut::map::{Map, MapParams, RiverParams, TilePos};
use extfut::player::{Dug, Player, Used};

fn map_of(seed: u64) -> Map {
    Map::generate(seed, &MapParams::default())
}

/// A hoard that is there to be dug, and the map it is on.
fn some_hoard() -> (Map, Hoards, TilePos) {
    for seed in 0..50 {
        let map = map_of(seed);
        let hoards = Hoards::bury(&map, seed, 3);
        if let Some(hoard) = hoards.hoards().first() {
            let pos = hoard.pos();
            return (map, hoards, pos);
        }
    }
    panic!("no map had room for a hoard");
}

/// Digs at `pos` until something other than "more to go" comes of it.
fn dig_through(player: &mut Player, map: &Map, hoards: &mut Hoards, pos: TilePos) -> Dug {
    for _ in 0..200 {
        player.rest(10.0);
        match player.dig_ground(map, hoards, pos) {
            Dug::Ground(Unearthing::Digging { .. }) => {}
            other => return other,
        }
    }
    panic!("the ground never gave up");
}

#[test]
fn hoards_lie_on_dry_floor_that_can_be_walked_to_and_well_apart() {
    let mut buried = 0;
    for seed in 0..60 {
        let map = map_of(seed);
        let hoards = Hoards::bury(&map, seed, 5);
        let reachable = map.reachable();
        let way_in = Player::spawn(&map).tile();
        let places: Vec<TilePos> = hoards.hoards().iter().map(|hoard| hoard.pos()).collect();
        assert!(places.len() <= 5, "seed {seed}");
        buried += places.len();
        for (i, &pos) in places.iter().enumerate() {
            assert!(reachable.contains(&pos), "seed {seed}: {pos:?} cannot be walked to");
            assert!(map.is_passable(pos) && map.cover(pos).is_none(), "seed {seed}: {pos:?}");
            assert!(map.rubble(pos).is_none() && !map.has_prop(pos), "seed {seed}: {pos:?}");
            let apart = |other: TilePos| {
                pos.x.abs_diff(other.x).max(pos.y.abs_diff(other.y)) as i32 >= HOARDS_APART
            };
            assert!(apart(way_in), "seed {seed}: {pos:?} is by the way in");
            for &other in &places[i + 1..] {
                assert!(apart(other), "seed {seed}: {pos:?} and {other:?} are close");
            }
        }
    }
    assert!(buried > 60, "hoards should be buried on most maps, not {buried} in all");
}

#[test]
fn a_seed_buries_the_same_hoards_every_time() {
    let map = map_of(7);
    let places = |hoards: &Hoards| -> Vec<TilePos> {
        hoards.hoards().iter().map(|hoard| hoard.pos()).collect()
    };
    let first = Hoards::bury(&map, 99, 6);
    assert_eq!(places(&first), places(&Hoards::bury(&map, 99, 6)));
    assert_ne!(places(&first), places(&Hoards::bury(&map, 100, 6)));
}

#[test]
fn no_more_than_the_most_are_buried_and_none_if_none_are_asked_for() {
    let map = map_of(3);
    assert!(Hoards::bury(&map, 1, 0).hoards().is_empty());
    assert!(Hoards::bury(&map, 1, 10_000).hoards().len() <= MAX_HOARDS as usize);
}

#[test]
fn nothing_is_buried_where_water_covers_everything() {
    // A river that fills the way does not make for hoards in the water.
    let params = MapParams {
        river: RiverParams { chance_percent: 100, width: 6, ..RiverParams::default() },
        ..MapParams::default()
    };
    for seed in 0..20 {
        let map = Map::generate(seed, &params);
        for hoard in Hoards::bury(&map, seed, 8).hoards() {
            assert!(map.cover(hoard.pos()).is_none(), "seed {seed}");
        }
    }
}

#[test]
fn a_hoard_comes_up_after_enough_digging_and_only_once() {
    let (_, mut hoards, pos) = some_hoard();
    let step = HOARD_EFFORT / 3;
    assert_eq!(hoards.dig(pos, step), Unearthing::Digging { left: HOARD_EFFORT - step });
    assert_eq!(hoards.dig(pos, step), Unearthing::Digging { left: HOARD_EFFORT - 2 * step });
    assert!(hoards.take_spoils().is_empty(), "nothing came up yet");
    assert_eq!(hoards.dig(pos, step), Unearthing::Found);
    let spoils = hoards.take_spoils();
    assert_eq!(spoils.len(), 1);
    assert_eq!(spoils[0].at, pos);
    assert!((HOARD_COINS.0..=HOARD_COINS.1).contains(&spoils[0].coins));
    assert!(!spoils[0].items.is_empty());
    for &(kind, count) in &spoils[0].items {
        assert!(count >= 1 && count <= kind.stack_limit(), "{} x{count}", kind.name());
    }
    assert!(hoards.take_spoils().is_empty(), "it comes up once");
    assert!(hoards.hoards().iter().all(|hoard| hoard.pos() != pos), "it is gone from the ground");
    assert!(hoards.is_searched(pos));
}

#[test]
fn digging_where_nothing_is_buried_finds_nothing_and_leaves_a_mark() {
    let (map, mut hoards, buried_at) = some_hoard();
    let empty = map
        .tiles()
        .map(|(pos, _)| pos)
        .find(|&pos| map.is_passable(pos) && hoards.hoards().iter().all(|h| h.pos() != pos))
        .unwrap();
    assert!(!hoards.is_searched(empty));
    assert_eq!(hoards.dig(empty, 99), Unearthing::Barren);
    assert!(hoards.is_searched(empty));
    assert!(hoards.searched().any(|pos| pos == empty));
    assert!(!hoards.is_searched(buried_at), "a hoard's own place is not dug until it is found");
}

#[test]
fn a_map_shows_the_nearest_hoard_not_yet_shown_and_then_the_next() {
    let map = map_of(11);
    let mut hoards = Hoards::bury(&map, 5, 6);
    let total = hoards.hoards().len();
    assert!(total >= 2, "need a few hoards to tell near from far");
    assert_eq!(hoards.unmarked(), total);
    assert_eq!(hoards.marks().count(), 0);
    let from = (0.0, 0.0);
    let nearest = hoards
        .hoards()
        .iter()
        .map(|hoard| hoard.pos())
        .min_by(|a, b| {
            let d = |p: &TilePos| (p.x as f32 - from.0).hypot(p.y as f32 - from.1);
            d(a).total_cmp(&d(b))
        })
        .unwrap();
    assert_eq!(hoards.reveal_nearest(from), Some(nearest));
    assert_eq!(hoards.marks().collect::<Vec<_>>(), vec![nearest]);
    let second = hoards.reveal_nearest(from).unwrap();
    assert_ne!(second, nearest, "the same one is not shown twice");
    assert_eq!(hoards.unmarked(), total - 2);
    assert_eq!(hoards.reveal_all(), total - 2);
    assert_eq!(hoards.reveal_nearest(from), None, "all have been shown");
    assert_eq!(hoards.reveal_all(), 0);
    assert_eq!(hoards.marks().count(), total);
}

#[test]
fn a_mark_goes_when_the_hoard_comes_up() {
    let (_, mut hoards, pos) = some_hoard();
    hoards.reveal_all();
    assert!(hoards.marks().any(|mark| mark == pos));
    for _ in 0..HOARD_EFFORT {
        hoards.dig(pos, 1);
    }
    assert!(hoards.marks().all(|mark| mark != pos));
}

#[test]
fn directions_are_given_with_north_up_the_map() {
    let here = (10.0, 10.0);
    assert_eq!(direction_to(here, TilePos::new(20, 10)), (10, "east"));
    assert_eq!(direction_to(here, TilePos::new(0, 10)), (10, "west"));
    assert_eq!(direction_to(here, TilePos::new(10, 0)), (10, "north"));
    assert_eq!(direction_to(here, TilePos::new(10, 25)), (15, "south"));
    assert_eq!(direction_to(here, TilePos::new(20, 0)).1, "north-east");
    assert_eq!(direction_to(here, TilePos::new(0, 20)).1, "south-west");
    assert_eq!(direction_to(here, TilePos::new(20, 20)).1, "south-east");
    assert_eq!(direction_to(here, TilePos::new(0, 0)).1, "north-west");
    assert_eq!(direction_to(here, TilePos::new(10, 10)).0, 0);
}

#[test]
fn the_player_digs_a_hoard_up_bout_by_bout() {
    let (map, mut hoards, pos) = some_hoard();
    let mut player = Player::at(pos);
    // Bare hands dig a little at a time, and then must rest.
    let first = player.dig_ground(&map, &mut hoards, pos);
    assert!(matches!(first, Dug::Ground(Unearthing::Digging { .. })), "{first:?}");
    assert_eq!(player.dig_ground(&map, &mut hoards, pos), Dug::Resting);
    assert_eq!(dig_through(&mut player, &map, &mut hoards, pos), Dug::Ground(Unearthing::Found));
    assert_eq!(hoards.take_spoils().len(), 1);
}

#[test]
fn the_ground_is_dug_within_reach_only() {
    let (map, mut hoards, pos) = some_hoard();
    // Someone far from it, on the way in.
    let mut player = Player::spawn(&map);
    let far = player.tile();
    assert!(far.x.abs_diff(pos.x).max(far.y.abs_diff(pos.y)) as i32 >= HOARDS_APART);
    assert_eq!(player.dig_ground(&map, &mut hoards, pos), Dug::Far);
    assert!(player.can_dig(), "being too far costs no bout");
}

#[test]
fn ground_already_dug_is_not_dug_again_and_costs_no_bout() {
    let (map, mut hoards, _) = some_hoard();
    let spot = Player::spawn(&map).tile();
    let mut player = Player::at(spot);
    let first = player.dig_ground(&map, &mut hoards, spot);
    // The way in has no hoard (they lie apart from it), so it is dug for nothing.
    assert_eq!(first, Dug::Ground(Unearthing::Barren));
    player.rest(10.0);
    assert_eq!(player.dig_ground(&map, &mut hoards, spot), Dug::Nothing);
    assert!(player.can_dig());
}

#[test]
fn the_dead_dig_no_ground() {
    let (map, mut hoards, pos) = some_hoard();
    let mut player = Player::at(pos);
    player.hurt(10_000);
    assert_eq!(player.dig_ground(&map, &mut hoards, pos), Dug::Dead);
}

#[test]
fn rubble_and_water_are_not_dug_as_ground() {
    for seed in 0..60 {
        let mut map = Map::generate(
            seed,
            &MapParams {
                river: RiverParams { chance_percent: 100, ..RiverParams::default() },
                ..MapParams::default()
            },
        );
        map.add_collapses(seed, &extfut::map::CollapseParams { count: 4, ..Default::default() });
        let mut hoards = Hoards::default();
        let tile = map
            .covers()
            .map(|(pos, _)| pos)
            .find(|&pos| map.is_passable(pos))
            .or_else(|| map.rubble_tiles().map(|(pos, _)| pos).next());
        let Some(tile) = tile else {
            continue;
        };
        let mut player = Player::at(tile);
        assert_eq!(player.dig_ground(&map, &mut hoards, tile), Dug::Nothing, "seed {seed}");
        assert!(!hoards.is_searched(tile));
        return;
    }
    panic!("no map had water or rubble to try");
}

#[test]
fn a_treasure_map_is_a_stacking_item_of_its_own_kind() {
    assert!(TREASURE_MAP.is_chart());
    assert_eq!(TREASURE_MAP.category(), Category::Map);
    assert!(TREASURE_MAP.stacks());
    assert!(TREASURE_MAP.fitting().is_none());
    assert!(TREASURE_MAP.value() > 0);
    assert!(!TREASURE_MAP.label().is_empty());
}

#[test]
fn reading_a_map_is_asked_of_the_game_and_the_map_stays_until_it_is_used_up() {
    let map = map_of(1);
    let mut player = Player::spawn(&map);
    assert_eq!(player.pick_up(&TREASURE_MAP, 2), 2);
    assert_eq!(player.use_item(0), Some(Used::Chart { kind: &TREASURE_MAP }));
    assert_eq!(player.inventory().stacks()[0].count(), 2, "nothing is used up by the asking");
}
