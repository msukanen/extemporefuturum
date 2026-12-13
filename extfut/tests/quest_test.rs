use extfut::map::{Map, MapParams, StairParams, TilePos};
use extfut::player::Player;
use extfut::quest::{
    COINS_PER_GOOD, EXPERIENCE_PER_GOOD, Errand, GATHER_FEWEST, GATHER_MOST, News, Quest,
    UNBAR_EXPERIENCE,
};

fn map(seed: u64) -> Map {
    let params = MapParams { stairs: StairParams { up: true, down: true }, ..MapParams::default() };
    Map::generate(seed, &params)
}

/// The first seeded errand that `wanted` says yes to.
fn find(wanted: fn(&Errand) -> bool) -> (Map, Quest) {
    (0..100)
        .find_map(|seed| {
            let map = map(seed);
            let quest = Quest::make(&map, seed)?;
            wanted(quest.errand()).then_some((map, quest))
        })
        .expect("some seed has one")
}

fn visit(player: &mut Player, quest: &mut Quest, pos: TilePos) -> Vec<News> {
    player.move_to(pos);
    quest.update(player)
}

#[test]
fn every_level_has_an_errand_of_one_kind_or_the_other_on_open_floor() {
    let (mut gathers, mut unbars) = (0, 0);
    for seed in 0..200 {
        let map = map(seed);
        let quest = Quest::make(&map, seed).expect("an errand");
        assert_eq!(Quest::make(&map, seed), Some(quest.clone()), "the same seed, the same errand");
        assert!(!quest.is_done());
        let places = match quest.errand() {
            Errand::Gather { at, lying, .. } => {
                gathers += 1;
                assert!((GATHER_FEWEST..=GATHER_MOST).contains(&(lying.len() as u32)), "seed {seed}");
                assert!(!quest.bars_stairs());
                lying.iter().copied().chain([*at]).collect()
            }
            Errand::Unbar { at, .. } => {
                unbars += 1;
                assert!(quest.bars_stairs());
                vec![*at]
            }
        };
        for pos in places {
            assert!(map.is_passable(pos) && map.cover(pos).is_none(), "seed {seed}");
            assert_eq!(map.stair_at(pos), None, "seed {seed}");
        }
    }
    assert!(gathers > 50 && unbars > 50, "{gathers} and {unbars}");
}

#[test]
fn gathered_things_are_paid_for_once_all_are_handed_over() {
    let (map, mut quest) = find(|errand| matches!(errand, Errand::Gather { .. }));
    let Errand::Gather { at, lying, .. } = quest.errand().clone() else { unreachable!() };
    let mut player = Player::spawn(&map);
    let coins = player.coins();
    let count = lying.len() as u32;

    // One first, handed over on its own.
    let news = visit(&mut player, &mut quest, lying[0]);
    assert!(matches!(news[..], [News::Gathered { carried: 1, .. }]));
    assert_eq!(visit(&mut player, &mut quest, at), vec![News::HandedOver { left: count - 1 }]);
    for &pos in &lying[1..] {
        visit(&mut player, &mut quest, pos);
    }
    assert!(!quest.is_done());
    let news = visit(&mut player, &mut quest, at);
    let paid = News::Paid {
        coins: count * COINS_PER_GOOD,
        experience: count * EXPERIENCE_PER_GOOD,
    };
    assert_eq!(news, vec![paid]);
    assert!(quest.is_done());
    assert_eq!(player.coins(), coins + count * COINS_PER_GOOD);
    // Paid once only.
    assert!(quest.update(&mut player).is_empty());
}

#[test]
fn finding_what_opens_the_way_unbars_it() {
    let (map, mut quest) = find(|errand| matches!(errand, Errand::Unbar { .. }));
    let Errand::Unbar { at, .. } = *quest.errand() else { unreachable!() };
    let mut player = Player::spawn(&map);
    assert!(quest.update(&mut player).is_empty());
    let news = visit(&mut player, &mut quest, at);
    assert!(matches!(news[..], [News::Unbarred { experience: UNBAR_EXPERIENCE, .. }]));
    assert!(quest.is_done() && !quest.bars_stairs());
}
