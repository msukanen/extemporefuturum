mod common;

use extfut::combat::Stats;
use extfut::map::{Cover, Map, MapParams, RiverParams, TilePos};
use extfut::player::{PLAYER_STATS, Player};
use extfut::enemy::{Enemy, Horde};
use extfut::stamina::{
    BASE_STAMINA, BLOW_COST, BLOW_PAUSE, REGAIN_PER_SECOND, RESTED_SHARE, STAMINA_PER_LEVEL,
    Stamina, WEAKEST_BLOW, capacity,
};
use extfut::swimming::{
    self, DROWNING, EXHAUSTED_PACE, MAX_SWIMMING, PRACTICE_STEP, Swimming, drain,
};

use common::{FRAME, steer};

fn river(width: i32) -> MapParams {
    MapParams {
        river: RiverParams { chance_percent: 100, width, ..RiverParams::default() },
        ..MapParams::default()
    }
}

/// A map with a river, and a tile of deep water with deep water for three tiles
/// eastwards of it.
fn deep_stretch() -> (Map, TilePos) {
    (0..200)
        .find_map(|seed| {
            let map = Map::generate(seed, &river(10));
            let start = map.covers().map(|(pos, _)| pos).find(|&pos| {
                (0..=3).all(|dx| map.cover(pos.offset(dx, 0)) == Some(Cover::Deep))
            })?;
            Some((map, start))
        })
        .expect("no deep water")
}

/// A spot of dry floor with no cover, and room around it.
fn dry_spot(map: &Map) -> TilePos {
    map.tiles()
        .map(|(pos, _)| pos)
        .find(|&pos| {
            map.cover(pos).is_none()
                && (-1..=1).all(|dx| (-1..=1).all(|dy| map.is_passable(pos.offset(dx, dy))))
        })
        .expect("no dry floor")
}

/// The way that keeps out of deep water as far as it can: deep tiles count for
/// a good many steps, shallows for a few.
fn dry_as_can_be(map: &Map, start: TilePos, goal: TilePos) -> Option<Vec<TilePos>> {
    use std::cmp::Reverse;
    use std::collections::{BinaryHeap, HashMap};
    let cost = |pos: TilePos| match map.cover(pos) {
        Some(Cover::Deep) => 12,
        Some(Cover::Shallow) => 3,
        _ => 1,
    };
    let mut best = HashMap::from([(start, (0, start))]);
    let mut queue = BinaryHeap::from([Reverse((0, start))]);
    while let Some(Reverse((spent, pos))) = queue.pop() {
        if pos == goal {
            let mut way = vec![goal];
            while *way.last()? != start {
                way.push(best[way.last()?].1);
            }
            way.reverse();
            return Some(way);
        }
        if spent > best[&pos].0 {
            continue;
        }
        for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
            let next = pos.offset(dx, dy);
            let total = spent + cost(next);
            if map.is_passable(next) && best.get(&next).is_none_or(|&(old, _)| total < old) {
                best.insert(next, (total, pos));
                queue.push(Reverse((total, next)));
            }
        }
    }
    None
}

fn treading_water(player: &mut Player, map: &Map, seconds: f32) {
    for _ in 0..(seconds / FRAME).round() as u32 {
        player.walk(map, 0.0, 0.0, FRAME);
    }
}

#[test]
fn stamina_grows_with_the_level() {
    assert_eq!(capacity(1), BASE_STAMINA);
    assert_eq!(capacity(5), BASE_STAMINA + 4 * STAMINA_PER_LEVEL);
    assert_eq!(capacity(0), BASE_STAMINA);
    let mut player = Player::at(TilePos::new(0, 0));
    assert_eq!(player.stamina_capacity(), BASE_STAMINA);
    assert_eq!(player.stamina(), BASE_STAMINA as f32);
    let levels = player.gain_experience(10_000);
    assert!(levels > 0);
    assert_eq!(player.stamina_capacity(), BASE_STAMINA + levels * STAMINA_PER_LEVEL);
    // What was added comes filled.
    assert_eq!(player.stamina(), player.stamina_capacity() as f32);
}

#[test]
fn spending_stamina_all_the_way_exhausts() {
    let mut stamina = Stamina::new();
    stamina.spend(30.0);
    assert_eq!(stamina.current(), 70.0);
    assert!(!stamina.is_exhausted());
    stamina.spend(-5.0);
    stamina.spend(f32::NAN);
    assert_eq!(stamina.current(), 70.0);
    stamina.spend(1_000.0);
    assert_eq!(stamina.current(), 0.0);
    assert!(stamina.is_exhausted());
}

#[test]
fn the_exhausted_must_get_a_fair_share_back_before_they_are_fit() {
    let mut stamina = Stamina::new();
    stamina.spend(1_000.0);
    let needed = BASE_STAMINA as f32 * RESTED_SHARE / REGAIN_PER_SECOND;
    stamina.regain(needed * 0.9, BASE_STAMINA);
    assert!(stamina.is_exhausted());
    stamina.regain(needed * 0.2, BASE_STAMINA);
    assert!(!stamina.is_exhausted());
    // Never over the capacity.
    stamina.regain(1_000.0, BASE_STAMINA);
    assert_eq!(stamina.current(), BASE_STAMINA as f32);
    // Spending some is not exhaustion.
    stamina.spend(60.0);
    assert!(!stamina.is_exhausted());
}

#[test]
fn swimming_is_learned_with_practice_that_gets_harder() {
    let mut swimming = Swimming::new();
    assert_eq!(swimming.level(), 0);
    assert_eq!(swimming.practise(PRACTICE_STEP - 0.1), 0);
    assert_eq!(swimming.practise(0.2), 1);
    // Each level takes more than the last.
    let to_two = PRACTICE_STEP * 4.0 - PRACTICE_STEP;
    assert_eq!(swimming.practise(to_two - 0.5), 0);
    assert_eq!(swimming.practise(1.0), 1);
    assert_eq!(swimming.level(), 2);
    assert_eq!(swimming.practise(-5.0), 0);
    assert_eq!(swimming.practise(f32::NAN), 0);
    // There is a best.
    swimming.practise(1.0e9);
    assert_eq!(swimming.level(), MAX_SWIMMING);
    assert_eq!(swimming.progress(), None);
    for level in 0..=MAX_SWIMMING + 3 {
        assert_eq!(Swimming::of_level(level).level(), level.min(MAX_SWIMMING));
    }
    let (gathered, needed) = Swimming::of_level(3).progress().unwrap();
    assert_eq!(gathered, 0.0);
    assert_eq!(needed, PRACTICE_STEP * (16.0 - 9.0));
}

#[test]
fn better_swimmers_are_quicker_and_tire_less_in_deep_water() {
    for level in 0..MAX_SWIMMING {
        let deep = |level| swimming::pace(Some(Cover::Deep), level, false);
        assert!(deep(level + 1) > deep(level));
        assert!(drain(Some(Cover::Deep), level + 1) < drain(Some(Cover::Deep), level));
        assert!(drain(Some(Cover::Shallow), level + 1) < drain(Some(Cover::Shallow), level));
    }
    // Even the best is slower in water than on land, and still tires.
    assert!(swimming::pace(Some(Cover::Deep), MAX_SWIMMING, false) < 0.8);
    assert!(drain(Some(Cover::Deep), MAX_SWIMMING) > 0.0);
    // Deep water is worse than shallows, and shallows than dry floor.
    assert!(drain(Some(Cover::Deep), 0) > drain(Some(Cover::Shallow), 0));
    assert!(swimming::pace(Some(Cover::Shallow), 0, false) > swimming::pace(Some(Cover::Deep), 5, false));
    assert_eq!(drain(None, 0), 0.0);
    assert_eq!(drain(Some(Cover::Wet), 0), 0.0);
    assert_eq!(swimming::pace(None, 0, false), 1.0);
    // The tired are slower wherever they are.
    for cover in [None, Some(Cover::Wet), Some(Cover::Shallow), Some(Cover::Deep)] {
        let rested = swimming::pace(cover, 3, false);
        assert!((swimming::pace(cover, 3, true) - rested * EXHAUSTED_PACE).abs() < 1e-6);
    }
}

#[test]
fn deep_water_wears_a_swimmer_out_and_teaches_them() {
    let (map, start) = deep_stretch();
    let mut player = Player::at(start);
    player.set_stats(Stats { hit_points: 10_000, ..PLAYER_STATS });
    treading_water(&mut player, &map, 2.0);
    let spent = BASE_STAMINA as f32 - player.stamina();
    assert!((spent - 2.0 * drain(Some(Cover::Deep), 0)).abs() < 0.5, "{spent}");
    assert!(player.swimming_progress().unwrap().0 > 1.9);
    assert_eq!(player.swimming(), 0);
    let before = player.swimming_progress().unwrap().0;
    // Practice comes to a level in the end.
    treading_water(&mut player, &map, PRACTICE_STEP);
    assert_eq!(player.swimming(), 1);
    assert!(player.swimming_progress().unwrap().0 < before + PRACTICE_STEP);
}

#[test]
fn walking_reports_the_levels_of_swimming_it_brought() {
    let (map, start) = deep_stretch();
    let mut player = Player::at(start);
    player.set_stats(Stats { hit_points: 10_000, ..PLAYER_STATS });
    let mut gained = 0;
    for _ in 0..(PRACTICE_STEP * 1.2 / FRAME) as u32 {
        gained += player.walk(&map, 0.0, 0.0, FRAME);
    }
    assert_eq!(gained, 1);
    assert_eq!(player.swimming(), 1);
}

#[test]
fn stamina_comes_back_on_dry_floor_but_not_in_water() {
    let (map, start) = deep_stretch();
    let mut player = Player::at(start);
    player.set_stats(Stats { hit_points: 10_000, ..PLAYER_STATS });
    treading_water(&mut player, &map, 3.0);
    let tired = player.stamina();
    assert!(tired < BASE_STAMINA as f32);
    // Nothing comes back in the water.
    treading_water(&mut player, &map, 1.0);
    assert!(player.stamina() < tired);
    let dry = Map::generate(3, &MapParams::default());
    player.move_to(dry_spot(&dry));
    let low = player.stamina();
    treading_water(&mut player, &dry, 2.0);
    assert!((player.stamina() - (low + 2.0 * REGAIN_PER_SECOND)).abs() < 0.5);
    treading_water(&mut player, &dry, 60.0);
    assert_eq!(player.stamina(), BASE_STAMINA as f32);
}

#[test]
fn wading_costs_a_little_and_wet_floor_nothing() {
    let map = (0..200)
        .map(|seed| Map::generate(seed, &river(4)))
        .find(|map| map.covers().any(|(_, cover)| cover == Cover::Shallow))
        .expect("no shallows");
    let shallow = map.covers().find(|&(_, cover)| cover == Cover::Shallow).unwrap().0;
    let mut player = Player::at(shallow);
    treading_water(&mut player, &map, 4.0);
    let spent = BASE_STAMINA as f32 - player.stamina();
    assert!(spent > 1.0 && spent < 4.0 * drain(Some(Cover::Deep), 0) / 2.0, "{spent}");
    if let Some(wet) = map.covers().find(|&(_, cover)| cover == Cover::Wet) {
        let mut player = Player::at(wet.0);
        player.set_stats(Stats { hit_points: 10_000, ..PLAYER_STATS });
        treading_water(&mut player, &map, 4.0);
        assert_eq!(player.stamina(), BASE_STAMINA as f32);
    }
}

#[test]
fn the_exhausted_in_deep_water_drown_a_little_at_a_time() {
    let (map, start) = deep_stretch();
    let mut player = Player::at(start);
    // Long enough to run out and then some.
    let runs_out = BASE_STAMINA as f32 / drain(Some(Cover::Deep), 0);
    treading_water(&mut player, &map, runs_out - 1.0);
    assert!(!player.is_exhausted());
    assert_eq!(player.hit_points(), PLAYER_STATS.hit_points);
    treading_water(&mut player, &map, 2.0);
    assert!(player.is_exhausted());
    let before = player.hit_points();
    treading_water(&mut player, &map, 5.0);
    let lost = before - player.hit_points();
    assert!((lost as f32 - 5.0 * DROWNING).abs() <= 1.0, "{lost}");
    // Which is no match for armor's say, as armor is no help in water.
    assert!(player.is_alive());
}

#[test]
fn drowning_ignores_armor_and_ends_in_death() {
    use extfut::item::SCRAP_BREASTPLATE;
    let (map, start) = deep_stretch();
    let mut player = Player::at(start);
    player.pick_up(&SCRAP_BREASTPLATE, 1);
    player.use_item(0);
    treading_water(&mut player, &map, 200.0);
    assert!(!player.is_alive());
    assert_eq!(player.hit_points(), 0);
    // Out of 100, 2 a second, in about 50 seconds once exhausted: armor did not
    // slow it.
    let lasted = BASE_STAMINA as f32 / drain(Some(Cover::Deep), 0)
        + PLAYER_STATS.hit_points as f32 / DROWNING;
    assert!(lasted < 200.0);
}

#[test]
fn the_exhausted_are_slower_until_rested() {
    let map = Map::generate(3, &MapParams::default());
    let spot = dry_spot(&map);
    let run = |player: &mut Player| {
        let from = player.position();
        for _ in 0..30 {
            player.walk(&map, 1.0, 0.0, FRAME);
        }
        player.position().0 - from.0
    };
    let mut fit = Player::at(spot);
    let mut tired = Player::at(spot);
    // Run out away from any water, which is not something the game does yet.
    tired.set_swimming(0);
    let fast = run(&mut fit);
    assert!(fast > 0.5);
    let (deep_map, start) = deep_stretch();
    let mut worn = Player::at(start);
    worn.set_stats(Stats { hit_points: 10_000, ..PLAYER_STATS });
    treading_water(&mut worn, &deep_map, 12.0);
    assert!(worn.is_exhausted());
    assert!(worn.pace(&deep_map) < swimming::pace(Some(Cover::Deep), 0, false));
    // Back on dry floor it is slow, then not.
    worn.move_to(dry_spot(&map));
    assert!((worn.pace(&map) - EXHAUSTED_PACE).abs() < 1e-6);
    let slow = run(&mut worn);
    assert!(slow < fast * 0.8, "{slow} against {fast}");
    treading_water(&mut worn, &map, 10.0);
    assert!(!worn.is_exhausted());
    assert_eq!(worn.pace(&map), 1.0);
}

#[test]
fn swimming_is_quicker_the_better_it_is_learned() {
    let (map, start) = deep_stretch();
    let distance = |level| {
        let mut player = Player::at(start);
        player.set_swimming(level);
        let from = player.position().0;
        for _ in 0..30 {
            player.walk(&map, 1.0, 0.0, FRAME);
        }
        player.position().0 - from
    };
    let (poor, good) = (distance(0), distance(MAX_SWIMMING));
    assert!(poor > 0.0, "{poor}");
    assert!(good > poor * 1.5, "{poor} against {good}");
}

#[test]
fn a_new_player_has_all_to_learn() {
    let player = Player::at(TilePos::new(0, 0));
    assert_eq!(player.swimming(), 0);
    assert!(!player.is_exhausted());
    let mut player = player;
    player.set_swimming(7);
    assert_eq!(player.swimming(), 7);
    player.set_swimming(99);
    assert_eq!(player.swimming(), MAX_SWIMMING);
}

#[test]
fn even_a_poor_swimmer_gets_across_the_widest_rivers_given_a_rest_between() {
    for seed in 0..12 {
        let map = Map::generate(seed, &river(12));
        let mut player = Player::spawn(&map);
        let mut deepest = 0.0_f32;
        for location in map.locations() {
            // Regain their breath on arrival, as a player would.
            if map.cover(player.tile()).is_none() {
                treading_water(&mut player, &map, 20.0);
            }
            let way = dry_as_can_be(&map, player.tile(), location.anchor()).expect("a way");
            for tile in way {
                assert!(steer(&mut player, &map, tile, 0.4), "seed {seed}: stuck at {:?} hp {} stamina {} cover {:?} making for {tile:?}", player.position(), player.hit_points(), player.stamina(), map.cover(player.tile()));
                deepest = deepest.max(BASE_STAMINA as f32 - player.stamina());
                assert!(player.is_alive(), "seed {seed}: drowned on the way to {tile:?}");
            }
        }
        assert!(player.is_alive(), "seed {seed}");
        assert!(deepest > 0.0 || map.covers().count() == 0, "seed {seed}: never got wet");
    }
}

#[test]
fn catching_ones_breath_fills_the_stamina_and_ends_exhaustion() {
    let (map, start) = deep_stretch();
    let mut player = Player::at(start);
    player.set_stats(Stats { hit_points: 10_000, ..PLAYER_STATS });
    treading_water(&mut player, &map, 12.0);
    assert!(player.is_exhausted());
    player.catch_breath();
    assert!(!player.is_exhausted());
    assert_eq!(player.stamina(), player.stamina_capacity() as f32);
}

/// Nobody's idea of a threat, and in no danger either.
const BYSTANDER: Stats =
    Stats { hit_points: 1_000_000, attack: 0, attack_speed: 0.0, melee_range: 0.0 };

/// A player and a bystander one tile apart, to hammer at.
fn punchbag() -> (Map, Player, Horde) {
    let (map, start) = (0..300)
        .find_map(|seed| {
            let map = Map::generate(seed, &MapParams::default());
            let start = map.tiles().map(|(pos, _)| pos).find(|&pos| {
                (-1..=2).all(|dx| (-1..=1).all(|dy| map.is_passable(pos.offset(dx, dy))))
            })?;
            Some((map, start))
        })
        .expect("no open stretch");
    let mut player = Player::at(start);
    player.set_stats(Stats { melee_range: 1.0, ..PLAYER_STATS });
    let mut horde = Horde::default();
    horde.add(Enemy::at(start.offset(1, 0), 1).with_stats(BYSTANDER));
    (map, player, horde)
}

/// Lets `seconds` pass in a fight, hitting if `attacking`; the blows' damage.
fn pass(map: &Map, player: &mut Player, horde: &mut Horde, attacking: bool, seconds: f32) -> Vec<u32> {
    (0..(seconds / FRAME).round() as u32)
        .flat_map(|_| {
            let blows = horde.fight(map, player, attacking, FRAME);
            player.walk(map, 0.0, 0.0, FRAME);
            blows
        })
        .map(|blow| blow.damage)
        .collect()
}

#[test]
fn each_blow_struck_takes_stamina() {
    let (map, mut player, mut horde) = punchbag();
    let before = player.stamina();
    let blows = pass(&map, &mut player, &mut horde, true, FRAME);
    assert_eq!(blows.len(), 1);
    assert!((before - player.stamina() - BLOW_COST).abs() < 1e-3);
}

#[test]
fn no_breath_comes_back_until_a_moment_after_the_last_blow() {
    let (map, mut player, mut horde) = punchbag();
    pass(&map, &mut player, &mut horde, true, FRAME);
    let after_blow = player.stamina();
    pass(&map, &mut player, &mut horde, false, BLOW_PAUSE * 0.5);
    assert_eq!(player.stamina(), after_blow, "still catching up with the blow");
    pass(&map, &mut player, &mut horde, false, BLOW_PAUSE + 1.0);
    assert!(player.stamina() > after_blow, "a breather brings it back");
}

/// Hammers away until it is no longer possible; the blows' damage.
fn until_exhausted(map: &Map, player: &mut Player, horde: &mut Horde) -> Vec<u32> {
    let mut damage = Vec::new();
    for _ in 0..(120.0 / FRAME) as u32 {
        damage.extend(pass(map, player, horde, true, FRAME));
        if player.is_exhausted() {
            break;
        }
    }
    damage
}

#[test]
fn hammering_on_weakens_the_blows_and_then_stops_them() {
    let (map, mut player, mut horde) = punchbag();
    let full = PLAYER_STATS.attack;
    let blows = until_exhausted(&map, &mut player, &mut horde);
    assert!(player.is_exhausted(), "it ran out");
    assert!(blows.len() > 10, "it takes a good while to get that tired");
    assert_eq!(blows[0], full, "fresh, a blow does all it can");
    let last = *blows.last().unwrap();
    assert!(last < full && last as f32 >= (full as f32 * WEAKEST_BLOW).floor());
    assert!(blows.windows(2).all(|pair| pair[1] <= pair[0]), "never stronger as it goes");
    // Still hammering gets nowhere for a while, and none of the stamina is back.
    let more = pass(&map, &mut player, &mut horde, true, 2.0);
    assert!(more.is_empty(), "exhausted, no blow lands");
    assert!(player.is_exhausted());
}

#[test]
fn a_breather_out_of_the_fight_gets_the_blows_back() {
    let (map, mut player, mut horde) = punchbag();
    until_exhausted(&map, &mut player, &mut horde);
    // Just enough to be fit again.
    let rest = BLOW_PAUSE + capacity(1) as f32 * RESTED_SHARE / REGAIN_PER_SECOND + 0.2;
    pass(&map, &mut player, &mut horde, false, rest);
    assert!(!player.is_exhausted());
    let blows = pass(&map, &mut player, &mut horde, true, 1.0);
    assert!(!blows.is_empty(), "can strike again");
    assert!(blows[0] < PLAYER_STATS.attack, "though not so hard as when fresh");
}

#[test]
fn being_winded_shows_before_being_exhausted() {
    let (map, mut player, mut horde) = punchbag();
    assert!(!player.is_winded());
    let mut winded_first = false;
    for _ in 0..600 {
        pass(&map, &mut player, &mut horde, true, FRAME);
        if player.is_winded() {
            winded_first = !player.is_exhausted();
            break;
        }
    }
    assert!(winded_first);
    assert!(player.blow_power() < 1.0 && player.blow_power() >= WEAKEST_BLOW);
}

#[test]
fn a_save_from_before_the_pause_still_loads() {
    let old = r#"{"current":42.0,"exhausted":false}"#;
    let stamina: Stamina = serde_json::from_str(old).unwrap();
    assert_eq!(stamina.current(), 42.0);
}
