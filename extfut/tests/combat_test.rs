mod common;

use extfut::combat::{Blow, Stats, Target};
use extfut::enemy::{Build, CONTACT, ENEMY_RADIUS, Enemy, Horde, Mood};
use extfut::map::{CollapseParams, Map, MapParams, TilePos};
use extfut::player::{PLAYER_RADIUS, PLAYER_STATS, Player};

use common::FRAME;

/// Nobody's idea of a threat, and in no danger either.
const BYSTANDER: Stats =
    Stats { hit_points: 1_000_000, attack: 0, attack_speed: 0.0, melee_range: 0.0 };

/// The player with another reach.
fn reaching(melee_range: f32) -> Stats {
    Stats { melee_range, ..PLAYER_STATS }
}

/// A map with a dry floor tile that has room for `length` tiles eastwards, with
/// a free tile all around.
fn open_stretch(length: i32) -> (Map, TilePos) {
    (0..300)
        .find_map(|seed| {
            let map = Map::generate(seed, &MapParams::default());
            let start = map.tiles().map(|(pos, _)| pos).find(|&pos| {
                (-1..=length).all(|dx| (-1..=1).all(|dy| map.is_passable(pos.offset(dx, dy))))
            })?;
            Some((map, start))
        })
        .expect("no open stretch")
}

/// Lets them trade blows where they stand.
fn fight(
    horde: &mut Horde,
    map: &Map,
    player: &mut Player,
    attacking: bool,
    seconds: f32,
) -> Vec<Blow> {
    (0..(seconds / FRAME).round() as u32)
        .flat_map(|_| horde.fight(map, player, attacking, FRAME))
        .collect()
}

fn gap(player: &Player, enemy: &Enemy) -> f32 {
    let (a, b) = (player.position(), enemy.position());
    (a.0 - b.0).hypot(a.1 - b.1)
}

#[test]
fn blows_land_only_within_range() {
    let (map, start) = open_stretch(5);
    let bodies = PLAYER_RADIUS + ENEMY_RADIUS;
    for apart in 1..=3 {
        let short = apart as f32 - bodies - 0.01;
        for (range, lands) in [(short, false), (short + 0.02, true), (short + 1.0, true)] {
            // The player's reach, then the enemy's.
            let mut player = Player::at(start);
            player.set_stats(reaching(range));
            let mut horde = Horde::default();
            horde.add(Enemy::at(start.offset(apart, 0), 1).with_stats(BYSTANDER));
            let blows = fight(&mut horde, &map, &mut player, true, 1.0);
            assert_eq!(!blows.is_empty(), lands, "player at {apart} with {range}");

            let mut player = Player::at(start);
            let mut horde = Horde::default();
            let stats = Stats { melee_range: range, ..Build::Medium.stats() };
            horde.add(Enemy::at(start.offset(apart, 0), 1).with_stats(stats));
            let blows = fight(&mut horde, &map, &mut player, false, 1.0);
            assert_eq!(!blows.is_empty(), lands, "enemy at {apart} with {range}");
        }
    }
}

#[test]
fn attack_speed_sets_how_often_blows_come() {
    // Short of what it takes to tire the player out, which stops their blows.
    const SPAN: f32 = 3.0;
    let (map, start) = open_stretch(3);
    for speed in [0.5, 0.6, 1.0, 1.5, 1.6, 3.0, 7.0] {
        let stats = Stats { attack_speed: speed, ..reaching(0.5) };
        let expected = (SPAN * speed) as usize;
        let mut player = Player::at(start);
        player.set_stats(stats);
        let mut horde = Horde::default();
        horde.add(Enemy::at(start.offset(1, 0), 1).with_stats(BYSTANDER));
        let blows = fight(&mut horde, &map, &mut player, true, SPAN).len();
        // One straight away, then one each time they are ready again.
        assert!((expected..=expected + 1).contains(&blows), "{speed}: {blows}");

        let mut player = Player::at(start);
        player.set_stats(BYSTANDER);
        let mut horde = Horde::default();
        horde.add(Enemy::at(start.offset(1, 0), 1).with_stats(stats));
        let blows = fight(&mut horde, &map, &mut player, false, SPAN).len();
        assert!((expected..=expected + 1).contains(&blows), "{speed}: {blows}");
    }
    // Having none means never striking at all.
    let mut player = Player::at(start);
    player.set_stats(Stats { attack_speed: 0.0, ..PLAYER_STATS });
    let mut horde = Horde::default();
    horde.add(Enemy::at(start.offset(1, 0), 1).with_stats(BYSTANDER));
    assert!(fight(&mut horde, &map, &mut player, true, 3.0).is_empty());
}

#[test]
fn the_player_strikes_only_when_attacking_and_cannot_hurry_it() {
    let (map, start) = open_stretch(3);
    let mut player = Player::at(start);
    let mut horde = Horde::default();
    horde.add(Enemy::at(start.offset(1, 0), 1).with_stats(BYSTANDER));
    assert!(fight(&mut horde, &map, &mut player, false, 3.0).is_empty());
    // Ready at once after waiting, but only the once.
    assert_eq!(horde.fight(&map, &mut player, true, FRAME).len(), 1);
    // Letting go and trying again is no quicker than holding on.
    let tapped: usize = (0..600)
        .map(|frame| horde.fight(&map, &mut player, frame % 2 == 0, FRAME).len())
        .sum();
    assert!(tapped as f32 <= 10.0 * PLAYER_STATS.attack_speed, "{tapped}");
}

#[test]
fn a_long_hitch_brings_no_flurry() {
    let (map, start) = open_stretch(3);
    let mut player = Player::at(start);
    let mut horde = Horde::default();
    horde.add(Enemy::at(start.offset(1, 0), 1));
    let blows = horde.fight(&map, &mut player, true, 60.0);
    assert_eq!(blows.len(), 2, "{blows:?}");
    for seconds in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert!(horde.fight(&map, &mut player, true, seconds).is_empty());
    }
}

#[test]
fn a_killed_enemy_is_gone() {
    let (map, start) = open_stretch(3);
    let mut player = Player::at(start);
    let mut horde = Horde::default();
    let enemy = Enemy::at(start.offset(1, 0), 1);
    let whole = enemy.stats().hit_points;
    horde.add(enemy);
    let needed = whole.div_ceil(PLAYER_STATS.attack);
    for n in 1..=needed {
        let blows: Vec<Blow> = loop {
            let blows = horde.fight(&map, &mut player, true, FRAME);
            let mine: Vec<Blow> = blows.into_iter().filter(|blow| blow.target == Target::Enemy).collect();
            if !mine.is_empty() {
                break mine;
            }
        };
        assert_eq!(blows.len(), 1);
        assert_eq!(blows[0].damage, PLAYER_STATS.attack);
        assert_eq!(blows[0].fatal, n == needed);
        if n < needed {
            assert_eq!(horde.enemies()[0].hit_points(), whole - n * PLAYER_STATS.attack);
        }
    }
    assert!(horde.enemies().is_empty());
    assert!(fight(&mut horde, &map, &mut player, true, 3.0).is_empty());
}

#[test]
fn the_nearest_in_range_takes_the_blow() {
    let (map, start) = open_stretch(5);
    let mut player = Player::at(start);
    player.set_stats(reaching(3.0));
    let mut horde = Horde::default();
    for (n, apart) in [3, 1, 2].into_iter().enumerate() {
        horde.add(Enemy::at(start.offset(apart, 0), n as u64).with_stats(Stats {
            hit_points: PLAYER_STATS.attack,
            ..BYSTANDER
        }));
    }
    for left in [[3, 2].as_slice(), &[3], &[]] {
        fight(&mut horde, &map, &mut player, true, 1.0 / PLAYER_STATS.attack_speed);
        let standing: Vec<i32> =
            horde.enemies().iter().map(|enemy| enemy.tile().x - start.x).collect();
        assert_eq!(standing, left);
    }
}

#[test]
fn the_dead_do_nothing_and_are_in_nobodys_way() {
    let (map, start) = open_stretch(4);
    let mut player = Player::at(start);
    let mut horde = Horde::default();
    horde.add(Enemy::at(start.offset(1, 0), 1).with_build(Build::Large));
    let blows = fight(&mut horde, &map, &mut player, false, 60.0);
    let needed = PLAYER_STATS.hit_points.div_ceil(Build::Large.stats().attack);
    assert_eq!(blows.len(), needed as usize);
    assert!(blows.iter().all(|blow| blow.target == Target::Player));
    assert_eq!(blows.iter().filter(|blow| blow.fatal).count(), 1);
    assert!(blows.last().unwrap().fatal);
    assert!(!player.is_alive());
    assert_eq!(player.hit_points(), 0);
    assert!(!player.can_reach(player.tile()));

    // No striking back, no walking and no notice taken.
    assert!(fight(&mut horde, &map, &mut player, true, 3.0).is_empty());
    let fallen = player.position();
    player.walk(&map, 1.0, 0.0, 1.0);
    for _ in 0..300 {
        horde.update(&map, &mut player, (1.0, 0.0), FRAME);
        assert_eq!(horde.enemies()[0].mood(), Mood::Wandering);
    }
    assert_eq!(player.position(), fallen);
}

#[test]
fn hurting_takes_off_hit_points_down_to_none() {
    let mut player = Player::at(TilePos::new(0, 0));
    assert_eq!(player.hit_points(), PLAYER_STATS.hit_points);
    assert!(!player.hurt(PLAYER_STATS.hit_points - 1));
    assert_eq!(player.hit_points(), 1);
    assert!(player.hurt(u32::MAX));
    // Only the once.
    assert!(!player.hurt(1));
    player.set_stats(Stats { hit_points: 0, ..PLAYER_STATS });
    assert!(player.is_alive());
    assert_eq!(player.hit_points(), 1);
}

#[test]
fn no_blow_goes_through_anything_solid() {
    let long = reaching(3.0);
    let (mut walls, mut corners) = (0, 0);
    for seed in 0..60 {
        let params = MapParams {
            collapses: CollapseParams { count: 6, ..CollapseParams::default() },
            ..MapParams::default()
        };
        let map = Map::generate(seed, &params);
        let open = |pos| map.is_passable(pos);
        for pos in map.tiles().map(|(pos, _)| pos).filter(|&pos| open(pos)) {
            // Straight across something one tile thick.
            let across = (!open(pos.offset(1, 0)) && open(pos.offset(2, 0)))
                .then(|| pos.offset(2, 0));
            // Past where two solid tiles meet at a corner, or past one of them.
            let aslant = ((!open(pos.offset(1, 0)) || !open(pos.offset(0, 1)))
                && open(pos.offset(1, 1)))
            .then(|| pos.offset(1, 1));
            walls += u32::from(across.is_some());
            corners += u32::from(aslant.is_some());
            for other in across.into_iter().chain(aslant) {
                let mut player = Player::at(pos);
                player.set_stats(long);
                let mut horde = Horde::default();
                let stats = Stats { melee_range: 3.0, ..Build::Medium.stats() };
                horde.add(Enemy::at(other, seed).with_stats(stats));
                let blows = horde.fight(&map, &mut player, true, FRAME);
                assert!(blows.is_empty(), "seed {seed}: {pos:?} to {other:?}");
            }
        }
    }
    assert!(walls > 100 && corners > 100, "{walls} {corners}");
}

#[test]
fn a_longer_reach_keeps_its_distance_and_strikes_first() {
    let (map, start) = open_stretch(6);
    let mut player = Player::at(start);
    let mut horde = Horde::default();
    horde.add(Enemy::at(start.offset(4, 0), 1).with_build(Build::Large));
    let mut blows = Vec::new();
    for _ in 0..180 {
        horde.update(&map, &mut player, (0.0, 0.0), FRAME);
        blows.extend(horde.fight(&map, &mut player, true, FRAME));
    }
    // It hits from where the player cannot hit back.
    let apart = gap(&player, &horde.enemies()[0]);
    let own = PLAYER_RADIUS + ENEMY_RADIUS + PLAYER_STATS.melee_range;
    assert!(apart > own + 0.1, "{apart}");
    let hits_player = |blow: &Blow| blow.target == Target::Player;
    assert!(!blows.is_empty() && blows.iter().all(hits_player), "{blows:?}");
    // Stepping in changes that.
    for _ in 0..30 {
        horde.update(&map, &mut player, (1.0, 0.0), FRAME);
        blows.extend(horde.fight(&map, &mut player, true, FRAME));
    }
    assert!(blows.iter().any(|blow| blow.target == Target::Enemy));
    // The others come as close as ever.
    for build in [Build::Small, Build::Medium] {
        let mut player = Player::at(start);
        let mut horde = Horde::default();
        horde.add(Enemy::at(start.offset(4, 0), 1).with_build(build));
        for _ in 0..180 {
            horde.update(&map, &mut player, (0.0, 0.0), FRAME);
        }
        let apart = gap(&player, &horde.enemies()[0]);
        assert!((apart - CONTACT).abs() < 0.01, "{build:?}: {apart}");
    }
}

#[test]
fn every_size_of_enemy_gets_within_reach_wherever_it_comes_from() {
    let mut tried = 0;
    for seed in 0..40 {
        let params = MapParams { twist_noise: 80, ..MapParams::default() };
        let map = Map::generate(seed, &params);
        let mut player = Player::spawn(&map);
        let Some(start) = map
            .locations()
            .iter()
            .filter_map(|location| common::path(&map, player.tile(), location.anchor()))
            .find(|way| way.len() > 8)
            .map(|way| way[8])
        else {
            continue;
        };
        tried += 1;
        for build in [Build::Small, Build::Medium, Build::Large] {
            player.set_stats(Stats { hit_points: 1000, ..PLAYER_STATS });
            let mut horde = Horde::default();
            horde.add(Enemy::at(start, seed).with_build(build));
            let mut hit = false;
            for _ in 0..900 {
                horde.update(&map, &mut player, (0.0, 0.0), FRAME);
                hit |= !horde.fight(&map, &mut player, false, FRAME).is_empty();
            }
            assert!(hit, "seed {seed}: {build:?} never struck");
        }
    }
    assert!(tried > 30, "{tried}");
}

#[test]
fn bigger_means_tougher_further_reaching_and_slower() {
    let [small, medium, large] =
        [Build::Small, Build::Medium, Build::Large].map(Build::stats);
    for (lesser, greater) in [(small, medium), (medium, large)] {
        assert!(lesser.hit_points < greater.hit_points);
        assert!(lesser.attack < greater.attack);
        assert!(lesser.melee_range < greater.melee_range);
        assert!(lesser.attack_speed > greater.attack_speed);
    }
    let mut seen = [0; 3];
    for seed in 0..100 {
        let map = Map::generate(seed, &MapParams::default());
        for enemy in Horde::spawn(&map, seed, 10).enemies() {
            assert_eq!(enemy.stats(), enemy.build().stats());
            assert_eq!(enemy.hit_points(), enemy.stats().hit_points);
            seen[enemy.build() as usize] += 1;
        }
    }
    assert!(seen.iter().all(|&count| count > 40), "{seen:?}");
    assert!(seen[1] > seen[0] + seen[2], "{seen:?}");
}
