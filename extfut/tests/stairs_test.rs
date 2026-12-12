use extfut::map::{Map, MapParams, StairParams, TilePos, Way};
use extfut::player::Player;

fn params(up: bool) -> MapParams {
    MapParams { stairs: StairParams { up, down: true }, ..MapParams::default() }
}

#[test]
fn a_map_has_only_the_stairs_asked_for() {
    let plain = Map::generate(3, &MapParams::default());
    assert_eq!((plain.stairs_up(), plain.stairs_down()), (None, None));
    let top = Map::generate(3, &params(false));
    assert_eq!(top.stairs_up(), None);
    assert!(top.stairs_down().is_some());
}

#[test]
fn stairs_stand_on_dry_open_floor_the_way_down_away_from_the_way_in() {
    for seed in 0..200 {
        let mut with = params(true);
        with.river.chance_percent = 100;
        with.chasm.chance_percent = 100;
        with.props.count = 40;
        with.collapses.count = 20;
        with.collapses.may_cut_off = true;
        let map = Map::generate(seed, &with);
        let up = map.stairs_up().expect("a way up");
        let down = map.stairs_down().expect("a way down");
        assert_ne!(up, down, "seed {seed}");
        for spot in [up, down] {
            assert!(map.is_passable(spot), "seed {seed}");
            assert_eq!(map.cover(spot), None, "seed {seed}");
        }
        let first = &map.locations()[0];
        assert!(map.locations().len() == 1 || !first.cells().any(|p| p == down), "seed {seed}");
    }
}

#[test]
fn a_river_breaking_in_later_leaves_the_stairs_dry() {
    for seed in 0..100 {
        let mut map = Map::generate(seed, &params(true));
        for river in 0..3 {
            map.add_river(seed * 7 + river, &MapParams::default().river);
        }
        for spot in [map.stairs_up(), map.stairs_down()].into_iter().flatten() {
            assert_eq!(map.cover(spot), None, "seed {seed}");
        }
    }
}

#[test]
fn a_map_saved_before_stairs_can_be_given_them() {
    let mut map = Map::generate(5, &MapParams::default());
    map.add_stairs(&StairParams { up: true, down: true });
    let (up, down) = (map.stairs_up(), map.stairs_down());
    assert!(up.is_some() && down.is_some());
    map.add_stairs(&StairParams { up: true, down: true });
    assert_eq!((map.stairs_up(), map.stairs_down()), (up, down));
}

#[test]
fn stairs_are_taken_on_stepping_onto_them_and_not_from_where_one_arrives() {
    let map = Map::generate(9, &params(true));
    let down = map.stairs_down().unwrap();
    assert_eq!(map.stair_at(down), Some(Way::Down));
    let mut player = Player::spawn(&map);

    // Come out on them: nothing happens until they are left and come back to.
    player.arrive(&map, down);
    assert_eq!(player.step_on_stairs(&map), None);
    let beside = beside(&map, down);
    player.move_to(beside);
    assert_eq!(player.step_on_stairs(&map), None);
    player.move_to(down);
    assert_eq!(player.step_on_stairs(&map), Some(Way::Down));
    assert_eq!(player.step_on_stairs(&map), None);
}

fn beside(map: &Map, pos: TilePos) -> TilePos {
    [(0, -1), (-1, 0), (1, 0), (0, 1)]
        .into_iter()
        .map(|(dx, dy)| pos.offset(dx, dy))
        .find(|&near| map.is_passable(near) && map.stair_at(near).is_none())
        .expect("floor beside the stairs")
}
