mod common;

use extfut::combat::{Blow, Stats, Target};
use extfut::critter::{CRITTER_EXPERIENCE, Critter, Flock};
use extfut::enemy::{Build, Enemy, Horde};
use extfut::experience::{Experience, FIRST_STEP, MAX_LEVEL, STEP_GROWTH, threshold};
use extfut::map::{Map, MapParams, TilePos};
use extfut::player::{ATTACK_PER_LEVEL, HIT_POINTS_PER_LEVEL, PLAYER_STATS, Player};

use common::FRAME;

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

/// Strikes until nothing more is in reach, returning the player's blows.
fn clear_out(map: &Map, player: &mut Player, horde: &mut Horde, flock: &mut Flock) -> Vec<Blow> {
    let mut mine = Vec::new();
    for _ in 0..6_000 {
        if horde.enemies().is_empty() && flock.critters().is_empty() {
            return mine;
        }
        let blows = horde.fight_with(map, player, flock, true, FRAME);
        for blow in blows {
            if blow.target == Target::Player {
                assert_eq!(blow.experience, 0);
            } else {
                mine.push(blow);
            }
        }
    }
    panic!("something is left standing");
}

#[test]
fn each_level_takes_more_than_the_one_before() {
    assert_eq!(threshold(1), 0);
    assert_eq!(threshold(2), FIRST_STEP);
    for level in 2..MAX_LEVEL {
        let last = threshold(level) - threshold(level - 1);
        let next = threshold(level + 1) - threshold(level);
        assert_eq!(next, last + STEP_GROWTH, "{level}");
    }
    // Levels there are none of count as the nearest there is.
    assert_eq!(threshold(0), 0);
    assert_eq!(threshold(MAX_LEVEL + 1), threshold(MAX_LEVEL));
    assert_eq!(threshold(u32::MAX), threshold(MAX_LEVEL));
}

#[test]
fn a_level_is_reached_exactly_at_its_threshold() {
    let mut experience = Experience::new();
    assert_eq!((experience.level(), experience.total()), (1, 0));
    for level in 2..=MAX_LEVEL {
        let short = threshold(level) - experience.total() - 1;
        assert_eq!(experience.gain(short), 0);
        assert_eq!(experience.level(), level - 1);
        let step = threshold(level) - threshold(level - 1);
        assert_eq!(experience.progress(), Some((step - 1, step)));
        assert_eq!(experience.gain(1), 1);
        assert_eq!(experience.level(), level);
        assert_eq!(experience.total(), threshold(level));
    }
    assert_eq!(experience.progress(), None);
}

#[test]
fn much_at_once_climbs_several_levels_but_no_further_than_the_top() {
    let mut experience = Experience::new();
    assert_eq!(experience.gain(threshold(4) + 3), 3);
    assert_eq!(experience.level(), 4);
    assert_eq!(experience.progress().map(|(gathered, _)| gathered), Some(3));
    assert_eq!(experience.gain(u32::MAX), MAX_LEVEL - 4);
    // It goes on counting as far as it can, with nothing more to climb.
    assert_eq!(experience.total(), u32::MAX);
    assert_eq!(experience.gain(100), 0);
    assert_eq!(experience.level(), MAX_LEVEL);
}

#[test]
fn a_level_toughens_without_healing_old_wounds() {
    let (_, start) = open_stretch(2);
    let mut player = Player::at(start);
    player.hurt(30);
    assert_eq!(player.gain_experience(FIRST_STEP - 1), 0);
    assert_eq!(player.stats(), PLAYER_STATS);

    assert_eq!(player.gain_experience(1), 1);
    assert_eq!(player.level(), 2);
    let whole = PLAYER_STATS.hit_points + HIT_POINTS_PER_LEVEL;
    assert_eq!(
        player.stats(),
        Stats {
            hit_points: whole,
            attack: PLAYER_STATS.attack + ATTACK_PER_LEVEL,
            ..PLAYER_STATS
        }
    );
    assert_eq!(player.hit_points(), whole - 30);

    // Several levels at once count one by one.
    assert_eq!(player.gain_experience(threshold(5) - FIRST_STEP), 3);
    assert_eq!(player.stats().hit_points, PLAYER_STATS.hit_points + 4 * HIT_POINTS_PER_LEVEL);
    assert_eq!(player.stats().attack, PLAYER_STATS.attack + 4 * ATTACK_PER_LEVEL);
    assert_eq!(player.hit_points(), player.stats().hit_points - 30);
}

#[test]
fn the_dead_learn_nothing() {
    let (_, start) = open_stretch(2);
    let mut player = Player::at(start);
    player.hurt(u32::MAX);
    assert_eq!(player.gain_experience(10_000), 0);
    assert_eq!(player.experience().total(), 0);
    assert_eq!(player.stats(), PLAYER_STATS);
    assert!(!player.is_alive());
}

#[test]
fn killing_pays_by_size_and_only_the_last_blow_does() {
    let (map, start) = open_stretch(3);
    assert!(Build::Small.experience() < Build::Medium.experience());
    assert!(Build::Medium.experience() < Build::Large.experience());
    for build in [Build::Small, Build::Medium, Build::Large] {
        let mut player = Player::at(start);
        // Not about to die before the other does.
        player.set_stats(Stats { hit_points: 10_000, melee_range: 2.0, ..PLAYER_STATS });
        let mut horde = Horde::default();
        horde.add(Enemy::at(start.offset(1, 0), 1).with_build(build));
        let blows = clear_out(&map, &mut player, &mut horde, &mut Flock::default());
        let (last, earlier) = blows.split_last().unwrap();
        assert!(last.fatal);
        assert_eq!(last.experience, build.experience());
        assert!(earlier.iter().all(|blow| blow.experience == 0 && !blow.fatal));
        assert_eq!(player.experience().total(), build.experience());
    }
}

#[test]
fn critters_pay_a_little() {
    let (map, start) = open_stretch(3);
    assert!(CRITTER_EXPERIENCE < Build::Small.experience());
    let mut player = Player::at(start);
    player.set_stats(Stats { melee_range: 8.0, ..PLAYER_STATS });
    let mut flock = Flock::default();
    flock.add(Critter::at(start.offset(1, 0), 1));
    flock.add(Critter::at(start.offset(2, 0), 2));
    let blows = clear_out(&map, &mut player, &mut Horde::default(), &mut flock);
    assert_eq!(blows.iter().filter(|blow| blow.experience > 0).count(), 2);
    assert!(blows.iter().all(|blow| blow.experience == 0 || blow.fatal));
    assert_eq!(player.experience().total(), 2 * CRITTER_EXPERIENCE);
}

#[test]
fn a_kill_can_climb_a_level_and_the_next_blow_is_the_stronger() {
    let (map, start) = open_stretch(3);
    let mut player = Player::at(start);
    player.set_stats(Stats { attack: 1_000, melee_range: 3.0, ..PLAYER_STATS });
    player.gain_experience(FIRST_STEP - 1);
    let mut horde = Horde::default();
    horde.add(Enemy::at(start.offset(1, 0), 1));
    horde.add(Enemy::at(start.offset(2, 0), 2));
    let blows = clear_out(&map, &mut player, &mut horde, &mut Flock::default());
    assert_eq!(blows.len(), 2, "{blows:?}");
    assert_eq!(player.level(), 2);
    // The blow that climbed the level did no more than before it.
    assert_eq!(blows[0].damage, 1_000);
    assert_eq!(blows[1].damage, 1_000 + ATTACK_PER_LEVEL);
}
