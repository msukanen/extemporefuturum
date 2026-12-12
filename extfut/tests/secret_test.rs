use extfut::hoard::{Hoards, Unearthing};
use extfut::map::{Map, MapParams, SecretParams, TilePos};
use extfut::player::{
    LEAN_SECONDS, Player, SEARCH_SECONDS, SEARCH_STAMINA, Searching,
};
use extfut::search::Search;

fn params(count: u32) -> MapParams {
    MapParams { secrets: SecretParams { count }, ..MapParams::default() }
}

fn with_secret() -> Map {
    (0..100)
        .map(|seed| Map::generate(seed, &params(1)))
        .find(|map| !map.secrets().is_empty())
        .expect("some map has room for a secret")
}

/// A player up against the hidden door of the first secret, and the way into it.
fn at_the_door(map: &Map) -> (Player, (f32, f32)) {
    let secret = &map.secrets()[0];
    let door = secret.door()[0];
    let (way, stand) = [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .into_iter()
        .map(|(dx, dy)| ((dx, dy), door.offset(-dx, -dy)))
        .find(|&(_, stand)| map.tile(stand).is_some() && map.is_passable(stand))
        .expect("floor before the door");
    let mut player = Player::at(stand);
    let way = (way.0 as f32, way.1 as f32);
    for _ in 0..50 {
        player.walk(map, way.0, way.1, 0.02);
    }
    (player, way)
}

fn raise(player: &mut Player, ranks: u32) {
    for _ in 0..ranks {
        player.learn_search();
    }
}

#[test]
fn each_rank_takes_a_share_of_what_is_left() {
    let mut search = Search::new();
    assert_eq!(search.percent(), 0.0);
    assert!((search.rank_up() - 10.0).abs() < 0.001);
    assert!((search.rank_up() - 9.0).abs() < 0.001);
    assert!((search.percent() - 19.0).abs() < 0.001);
    for _ in 0..500 {
        search.rank_up();
    }
    assert!(search.percent() <= 100.0 && search.percent() > 99.0);
}

#[test]
fn climbing_a_level_ranks_searching_up() {
    let mut player = Player::at(TilePos::new(0, 0));
    let levels = player.gain_experience(10_000);
    let mut expected = Search::new();
    for _ in 0..levels {
        expected.rank_up();
    }
    assert!(levels > 1);
    assert_eq!(player.search(), expected);
}

#[test]
fn secrets_leave_the_rest_of_the_map_as_it_was() {
    let mut hidden = 0;
    for seed in 0..60 {
        let plain = Map::generate(seed, &params(0));
        let secretive = Map::generate(seed, &params(3));
        assert!(plain.tiles().eq(secretive.tiles()), "seed {seed}: the floor changed");
        assert!(plain.covers().eq(secretive.covers()));
        for secret in secretive.secrets() {
            hidden += 1;
            assert!(secret.difficulty() < 100);
            assert_eq!(secret.door().len(), params(0).corridor_width as usize);
            for &pos in secret.door().iter().chain(secret.room()) {
                assert!(secretive.tile(pos).is_none(), "seed {seed}: {pos:?} shows");
                assert!(secretive.cover(pos).is_none());
                assert!(!secretive.is_passable(pos));
            }
        }
    }
    assert!(hidden > 60, "only {hidden} secrets on 60 maps");
}

#[test]
fn an_opened_secret_can_be_walked_into() {
    for seed in 0..60 {
        let mut map = Map::generate(seed, &params(3));
        let secrets = map.secrets().to_vec();
        for (index, secret) in secrets.iter().enumerate() {
            assert_eq!(map.secret_behind(secret.door()[0]), Some(index));
            assert!(map.open_secret(index));
            assert!(!map.open_secret(index), "opened twice");
            assert_eq!(map.secret_behind(secret.door()[0]), None);
        }
        let reachable = map.reachable();
        for secret in &secrets {
            for &pos in secret.door().iter().chain(secret.room()) {
                assert!(reachable.contains(&pos), "seed {seed}: cannot get to {pos:?}");
            }
        }
    }
}

#[test]
fn leaning_on_the_wall_for_a_while_gives_it_away() {
    let map = with_secret();
    let (mut player, (dx, dy)) = at_the_door(&map);
    let most = LEAN_SECONDS * 0.8;
    assert_eq!(player.lean(&map, dx, dy, most), None);
    assert_eq!(player.lean(&map, -dx, -dy, 0.01), None, "stepping away starts over");
    assert_eq!(player.lean(&map, dx, dy, most), None);
    assert_eq!(player.lean(&map, dx, dy, most), Some(0));
}

#[test]
fn searching_finds_what_the_skill_is_up_to() {
    let map = with_secret();
    let (mut player, _) = at_the_door(&map);
    let difficulty = map.secrets()[0].difficulty();
    let run = |player: &mut Player| {
        player.rest(100.0);
        assert!(player.begin_search());
        assert!(matches!(player.search_on(&map, true, SEARCH_SECONDS / 2.0), Searching::Busy(50)));
        player.search_on(&map, true, SEARCH_SECONDS / 2.0 + 0.01)
    };
    assert_eq!(run(&mut player), Searching::Done(vec![]), "nothing at 0%");
    assert_eq!(player.notice_secret(&map), None);
    // Ranks enough to be sure of it.
    raise(&mut player, 80);
    assert!(player.search().percent() > difficulty as f32);
    assert_eq!(run(&mut player), Searching::Done(vec![0]));
}

#[test]
fn moving_breaks_a_search_off_and_searching_tires() {
    let map = with_secret();
    let (mut player, _) = at_the_door(&map);
    let before = player.stamina();
    assert!(player.begin_search());
    assert!(!player.begin_search(), "one at a time");
    assert!((before - player.stamina() - SEARCH_STAMINA).abs() < 0.001);
    assert_eq!(player.search_on(&map, false, 0.1), Searching::Not);
    assert_eq!(player.search_on(&map, true, 100.0), Searching::Not);
    let mut searches = 0;
    while player.begin_search() {
        player.search_on(&map, false, 0.1);
        searches += 1;
        assert!(searches < 100, "searching never tires");
    }
}

#[test]
fn an_unmarked_hoard_is_told_from_a_marked_one() {
    let map = Map::generate(3, &MapParams::default());
    for marked in [false, true] {
        let mut hoards = Hoards::bury(&map, 7, 1);
        if marked {
            hoards.reveal_all();
        }
        let pos = hoards.hoards()[0].pos();
        while hoards.dig(pos, 1) != Unearthing::Found {}
        assert_eq!(hoards.take_spoils()[0].marked, marked);
    }
}
