mod common;

use extfut::combat::{Blow, Stats, Target};
use extfut::critter::{
    BOLT_SPEED, CRITTER_RADIUS, CRITTER_STATS, Critter, EATING_REACH, Flock, POTTER_SPEED,
    SHY_DISTANCE, Temper, WINDED_SPEED,
};
use extfut::enemy::{ENEMY_RADIUS, Enemy, Horde};
use extfut::item::{Material, RAW_MEAT};
use extfut::map::{CollapseParams, Cover, Map, MapParams, TilePos};
use extfut::player::{PLAYER_RADIUS, PLAYER_STATS, Player, WALK_SPEED};

use common::FRAME;

/// Nobody's idea of a threat, and in no danger either.
const BYSTANDER: Stats =
    Stats { hit_points: 1_000_000, attack: 0, attack_speed: 0.0, melee_range: 0.0 };

/// A map with a square of dry floor `size` tiles across, and its middle.
fn open_ground(size: i32) -> (Map, TilePos) {
    let half = size / 2;
    (0..500)
        .find_map(|seed| {
            let map = Map::generate(seed, &MapParams::default());
            let middle = map.tiles().map(|(pos, _)| pos).find(|&pos| {
                (-half..=half).all(|dx| {
                    (-half..=half).all(|dy| {
                        let near = pos.offset(dx, dy);
                        map.is_passable(near) && map.cover(near).is_none()
                    })
                })
            })?;
            Some((map, middle))
        })
        .expect("no open ground")
}

/// One critter on its own.
fn lone(pos: TilePos, seed: u64) -> Flock {
    let mut flock = Flock::default();
    flock.add(Critter::at(pos, seed));
    flock
}

fn apart(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// A frame of everybody moving, with no enemies about.
fn step(map: &Map, player: &mut Player, flock: &mut Flock, heading: (f32, f32)) {
    Horde::default().update_with(map, player, flock, heading, FRAME);
}

/// Kills a critter beside a player who can reach it, leaving its food there.
fn kill_one(map: &Map, player: &mut Player, at: TilePos) -> Flock {
    let mut flock = lone(at, 7);
    let mut horde = Horde::default();
    let stats = player.stats();
    player.set_stats(Stats { attack: CRITTER_STATS.hit_points, melee_range: 3.0, ..stats });
    let blows = horde.fight_with(map, player, &mut flock, true, FRAME);
    assert!(blows.len() == 1 && blows[0].fatal, "{blows:?}");
    player.set_stats(stats);
    flock
}

#[test]
fn left_alone_they_potter_about_on_open_ground() {
    let mut moved = 0;
    for seed in 0..20 {
        let map = Map::generate(seed, &MapParams::default());
        let mut flock = Flock::spawn(&map, seed, 12);
        let mut player = Player::spawn(&map);
        // The dead disturb nobody.
        player.hurt(u32::MAX);
        let starts: Vec<_> = flock.critters().iter().map(Critter::position).collect();
        for _ in 0..600 {
            let were: Vec<_> = flock.critters().iter().map(Critter::position).collect();
            step(&map, &mut player, &mut flock, (0.0, 0.0));
            for (critter, was) in flock.critters().iter().zip(were) {
                assert!(critter.fits(&map), "seed {seed}");
                assert_eq!(critter.temper(), Temper::Pottering);
                // Jostling aside, no faster than an amble.
                let stride = apart(critter.position(), was);
                assert!(stride < POTTER_SPEED * FRAME + 2.0 * CRITTER_RADIUS, "{stride}");
            }
        }
        moved += flock
            .critters()
            .iter()
            .zip(starts)
            .filter(|(critter, start)| apart(critter.position(), *start) > 0.5)
            .count();
    }
    assert!(moved > 120, "{moved}");
}

#[test]
fn they_edge_away_from_a_player_who_comes_close() {
    let (map, middle) = open_ground(9);
    let mut player = Player::at(middle.offset(-3, 0));
    let mut flock = lone(middle, 1);
    let before = apart(player.position(), flock.critters()[0].position());
    assert!(before <= SHY_DISTANCE);
    step(&map, &mut player, &mut flock, (0.0, 0.0));
    assert_eq!(flock.critters()[0].temper(), Temper::Wary);
    for _ in 0..90 {
        step(&map, &mut player, &mut flock, (0.0, 0.0));
        assert_ne!(flock.critters()[0].temper(), Temper::Bolting);
    }
    // Far enough off to settle down again.
    let critter = &flock.critters()[0];
    assert!(apart(player.position(), critter.position()) > SHY_DISTANCE);
}

#[test]
fn up_close_they_bolt_and_then_have_to_slow_down() {
    let (map, middle) = open_ground(9);
    for seed in 0..30 {
        let mut player = Player::at(middle.offset(-1, 0));
        let mut flock = lone(middle, seed);
        let mut seen = Vec::new();
        let (mut quickest, mut bolting, mut winded) = (0.0_f32, 0.0, 0.0);
        for _ in 0..240 {
            let was = flock.critters()[0].position();
            step(&map, &mut player, &mut flock, (0.0, 0.0));
            let critter = &flock.critters()[0];
            let speed = apart(critter.position(), was) / FRAME;
            match critter.temper() {
                Temper::Bolting => {
                    bolting += FRAME;
                    quickest = quickest.max(speed);
                }
                Temper::Winded => {
                    winded += FRAME;
                    assert!(speed < WINDED_SPEED * 1.05, "seed {seed}: {speed}");
                }
                _ => {}
            }
            if seen.last() != Some(&critter.temper()) {
                seen.push(critter.temper());
            }
            if seen.len() > 2 {
                break;
            }
        }
        assert_eq!(seen[..2], [Temper::Bolting, Temper::Winded], "seed {seed}");
        // Faster than the player, though not for long.
        assert!(quickest > WALK_SPEED && quickest < BOLT_SPEED * 1.05, "seed {seed}: {quickest}");
        assert!((0.55..=1.05).contains(&bolting), "seed {seed}: {bolting}");
        assert!(winded > 1.7, "seed {seed}: {winded}");
        let gone = apart(player.position(), flock.critters()[0].position());
        assert!(gone > 2.0, "seed {seed}: {gone}");
    }
}

#[test]
fn a_blow_sends_them_bolting_unless_they_are_out_of_breath() {
    let (map, middle) = open_ground(7);
    let mut player = Player::at(middle.offset(-3, 0));
    player.set_stats(Stats { attack: 1, melee_range: 4.0, ..PLAYER_STATS });
    let mut flock = lone(middle, 3);
    let mut horde = Horde::default();
    let blows = horde.fight_with(&map, &mut player, &mut flock, true, FRAME);
    assert_eq!(blows.len(), 1);
    assert_eq!(blows[0].target, Target::Critter);
    assert!(!blows[0].fatal);
    let critter = &flock.critters()[0];
    assert_eq!(critter.hit_points(), CRITTER_STATS.hit_points - 1);
    assert_eq!(critter.temper(), Temper::Bolting);

    // Wait for it to tire, and strike again from wherever it got to.
    let mut away = Player::at(middle);
    away.hurt(u32::MAX);
    while flock.critters()[0].temper() != Temper::Winded {
        step(&map, &mut away, &mut flock, (0.0, 0.0));
    }
    let tile = flock.critters()[0].tile();
    let mut player = Player::at(tile);
    player.set_stats(Stats { attack: 1, ..PLAYER_STATS });
    let blows = horde.fight_with(&map, &mut player, &mut flock, true, FRAME);
    assert_eq!(blows.len(), 1);
    assert_eq!(flock.critters()[0].temper(), Temper::Winded);
}

#[test]
fn they_never_strike_back() {
    let (map, middle) = open_ground(5);
    let mut player = Player::at(middle);
    let mut flock = lone(middle.offset(1, 0), 1);
    let mut horde = Horde::default();
    for _ in 0..600 {
        assert!(horde.fight_with(&map, &mut player, &mut flock, false, FRAME).is_empty());
    }
    assert_eq!(player.hit_points(), PLAYER_STATS.hit_points);
    assert_eq!(flock.critters().len(), 1);
}

#[test]
fn reach_goes_by_how_small_they_are() {
    let (map, middle) = open_ground(7);
    let bodies = PLAYER_RADIUS + CRITTER_RADIUS;
    for far in 1..=3 {
        for (range, lands) in [(far as f32 - bodies - 0.01, false), (far as f32 - bodies + 0.01, true)]
        {
            let mut player = Player::at(middle);
            player.set_stats(Stats { melee_range: range, ..PLAYER_STATS });
            let mut flock = lone(middle.offset(far, 0), 1);
            let blows = Horde::default().fight_with(&map, &mut player, &mut flock, true, FRAME);
            assert_eq!(!blows.is_empty(), lands, "{far} with {range}");
        }
    }
}

#[test]
fn anything_that_fights_back_takes_the_blows_first() {
    let (map, middle) = open_ground(7);
    let mut player = Player::at(middle);
    player.set_stats(Stats { melee_range: 3.0, ..PLAYER_STATS });
    // The critter is the nearer of the two.
    let mut flock = lone(middle.offset(1, 0), 1);
    let mut horde = Horde::default();
    horde.add(
        Enemy::at(middle.offset(-2, 0), 1)
            .with_stats(Stats { hit_points: 2 * PLAYER_STATS.attack, ..BYSTANDER }),
    );
    let blows: Vec<Blow> = (0..180)
        .flat_map(|_| horde.fight_with(&map, &mut player, &mut flock, true, FRAME))
        .collect();
    let targets: Vec<Target> = blows.iter().map(|blow| blow.target).collect();
    let (enemy, critter) = (Target::Enemy, Target::Critter);
    assert_eq!(targets, [enemy, enemy, critter, critter]);
    assert!(horde.enemies().is_empty() && flock.critters().is_empty());
    assert_eq!(flock.food().len(), 1);
}

#[test]
fn a_killed_critter_leaves_food() {
    let (map, middle) = open_ground(5);
    let mut player = Player::at(middle);
    let flock = kill_one(&map, &mut player, middle.offset(2, 0));
    assert!(flock.critters().is_empty());
    let [food] = flock.food() else {
        panic!("{:?}", flock.food());
    };
    assert_eq!(food.kind.name(), RAW_MEAT.name());
    assert_eq!(food.at, (middle.x as f32 + 2.0, middle.y as f32));
    assert!(food.kind.heals() > 0);
    assert_eq!(food.kind.materials()[0].material, Material::Meat);
}

#[test]
fn food_is_eaten_only_by_the_hurt_who_come_to_it() {
    let (map, middle) = open_ground(5);
    let heals = RAW_MEAT.heals();
    let mut player = Player::at(middle);
    let mut flock = kill_one(&map, &mut player, middle.offset(2, 0));

    // Hurt, but not there yet.
    player.hurt(heals + 5);
    assert!(apart(player.position(), flock.food()[0].at) > EATING_REACH);
    assert!(flock.feed(&mut player).is_empty());
    // There, but unhurt.
    player.set_stats(PLAYER_STATS);
    player.move_to(middle.offset(2, 0));
    assert!(flock.feed(&mut player).is_empty());
    assert_eq!(flock.food().len(), 1);

    player.hurt(heals + 5);
    let meals = flock.feed(&mut player);
    assert_eq!(meals.len(), 1);
    assert_eq!(meals[0].healed, heals);
    assert_eq!(player.hit_points(), PLAYER_STATS.hit_points - 5);
    assert!(flock.food().is_empty());
    assert!(flock.feed(&mut player).is_empty());

    // Never past what they started with, and no good to the dead.
    player.move_to(middle);
    let mut flock = kill_one(&map, &mut player, middle);
    player.set_stats(PLAYER_STATS);
    player.hurt(1);
    assert_eq!(flock.feed(&mut player)[0].healed, 1);
    assert_eq!(player.hit_points(), PLAYER_STATS.hit_points);
    let mut flock = kill_one(&map, &mut player, middle);
    player.hurt(u32::MAX);
    assert!(flock.feed(&mut player).is_empty());
    assert_eq!(player.heal(10), 0);
    assert!(!player.is_alive());
}

#[test]
fn walking_to_the_food_gets_it_eaten() {
    let (map, middle) = open_ground(7);
    let mut player = Player::at(middle);
    let mut flock = kill_one(&map, &mut player, middle.offset(2, 0));
    player.hurt(50);
    for _ in 0..60 {
        step(&map, &mut player, &mut flock, (1.0, 0.0));
        flock.feed(&mut player);
    }
    assert!(flock.food().is_empty());
    assert_eq!(player.hit_points(), PLAYER_STATS.hit_points - 50 + RAW_MEAT.heals());
}

#[test]
fn a_player_who_keeps_after_one_catches_it() {
    let (mut caught, mut tried, mut longest) = (0, 0, 0.0_f32);
    for seed in 0..60 {
        let map = Map::generate(seed, &MapParams::default());
        let mut player = Player::spawn(&map);
        // One a fair walk away.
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
        let mut flock = lone(start, seed);
        let mut horde = Horde::default();
        let mut way: Vec<TilePos> = Vec::new();
        for frame in 0..60 * 40 {
            let Some(critter) = flock.critters().first() else {
                caught += 1;
                longest = longest.max(frame as f32 * FRAME);
                break;
            };
            // Make for the next tile on the way to it.
            if frame % 6 == 0 {
                way = common::path(&map, player.tile(), critter.tile()).unwrap_or_default();
            }
            let (x, y) = player.position();
            let goal = way
                .iter()
                .skip(1)
                .find(|tile| apart((x, y), (tile.x as f32, tile.y as f32)) > 0.4)
                .map_or(critter.position(), |tile| (tile.x as f32, tile.y as f32));
            let (dx, dy) = (goal.0 - x, goal.1 - y);
            let length = dx.hypot(dy).max(0.001);
            horde.update_with(&map, &mut player, &mut flock, (dx / length, dy / length), FRAME);
            horde.fight_with(&map, &mut player, &mut flock, true, FRAME);
            assert!(player.fits(&map), "seed {seed}");
            assert!(flock.critters().iter().all(|c| c.fits(&map)), "seed {seed}");
        }
    }
    println!("caught {caught} of {tried}, the longest chase {longest} s");
    assert!(tried > 40 && caught == tried, "{caught} of {tried}");
}

#[test]
fn they_keep_out_of_water_they_are_not_already_in() {
    let wet = |map: &Map, pos| map.cover(pos).is_some_and(Cover::is_water);
    let (mut dry_frames, mut dipped) = (0u32, 0u32);
    for seed in 0..20 {
        let params = MapParams {
            river: extfut::map::RiverParams { chance_percent: 100, ..Default::default() },
            ..MapParams::default()
        };
        let map = Map::generate(seed, &params);
        let mut flock = Flock::spawn(&map, seed, 30);
        let mut player = Player::spawn(&map);
        player.hurt(u32::MAX);
        for _ in 0..900 {
            let were: Vec<bool> =
                flock.critters().iter().map(|c| wet(&map, c.tile())).collect();
            step(&map, &mut player, &mut flock, (0.0, 0.0));
            for (critter, was_wet) in flock.critters().iter().zip(were) {
                if !was_wet {
                    dry_frames += 1;
                    dipped += u32::from(wet(&map, critter.tile()));
                }
            }
        }
    }
    // Slipping in at a corner now and then is no matter.
    assert!(dipped * 2000 < dry_frames, "{dipped} of {dry_frames}");
}

#[test]
fn they_start_on_dry_floor_away_from_the_way_in() {
    let mut total = 0;
    for seed in 0..60 {
        let map = Map::generate(seed, &MapParams::default());
        let flock = Flock::spawn(&map, seed, 10);
        let way_in = Player::spawn(&map).position();
        total += flock.critters().len();
        for (n, critter) in flock.critters().iter().enumerate() {
            let tile = critter.tile();
            assert!(map.is_passable(tile) && map.cover(tile).is_none(), "seed {seed}");
            assert!(apart(critter.position(), way_in) > SHY_DISTANCE, "seed {seed}");
            assert_eq!(critter.hit_points(), CRITTER_STATS.hit_points);
            for other in &flock.critters()[..n] {
                let off = tile.x.abs_diff(other.tile().x).max(tile.y.abs_diff(other.tile().y));
                assert!(off >= 3, "seed {seed}");
            }
        }
        // The same every time.
        let again = Flock::spawn(&map, seed, 10);
        let places = |flock: &Flock| -> Vec<_> {
            flock.critters().iter().map(Critter::position).collect()
        };
        assert_eq!(places(&flock), places(&again));
    }
    assert!(total > 580, "{total}");
}

#[test]
fn bodies_do_not_end_up_inside_each_other() {
    let (map, middle) = open_ground(9);
    let mut player = Player::at(middle.offset(-4, 0));
    let mut flock = Flock::default();
    for n in 0..6 {
        flock.add(Critter::at(middle.offset(n % 3 - 1, n / 3), n as u64));
    }
    let mut horde = Horde::default();
    horde.add(Enemy::at(middle.offset(3, 0), 1));
    let (mut deepest, mut squeezed) = (0.0_f32, 0);
    for frame in 0..600 {
        let heading = if frame % 200 < 100 { (1.0, 0.0) } else { (-1.0, 0.2) };
        horde.update_with(&map, &mut player, &mut flock, heading, FRAME);
        for critter in flock.critters() {
            let own = critter.position();
            let into = PLAYER_RADIUS + CRITTER_RADIUS - apart(own, player.position());
            deepest = deepest.max(into);
            for enemy in horde.enemies() {
                let into = ENEMY_RADIUS + CRITTER_RADIUS - apart(own, enemy.position());
                squeezed = if into > 0.15 { squeezed + 1 } else { squeezed };
            }
        }
    }
    assert!(deepest < 0.1, "{deepest}");
    // An enemy and the player may catch one between them, but not for long.
    assert!(squeezed < 120, "{squeezed}");
}

#[test]
fn buried_ones_get_clear_and_buried_food_is_lost() {
    let mut buried = 0;
    for seed in 0..40 {
        let params = MapParams {
            collapses: CollapseParams { count: 0, ..CollapseParams::default() },
            ..MapParams::default()
        };
        let mut map = Map::generate(seed, &params);
        let mut flock = Flock::spawn(&map, seed, 40);
        let Some(threat) = map.threaten_collapse(seed, &CollapseParams::default(), None, 0) else {
            continue;
        };
        let tiles = threat.tiles().to_vec();
        // Food where the rocks are about to land, and food well clear of them.
        let mut player = Player::at(tiles[0]);
        let doomed = kill_one(&map, &mut player, tiles[0]);
        assert_eq!(doomed.food().len(), 1);
        let mut both = doomed.clone();
        for (n, &pos) in tiles.iter().enumerate() {
            both.add(Critter::at(pos, n as u64));
            flock.add(Critter::at(pos, n as u64));
        }
        map.tick(1);
        buried += tiles.iter().filter(|&&pos| !map.is_passable(pos)).count();
        both.get_clear(&map);
        flock.get_clear(&map);
        assert!(both.food().is_empty(), "seed {seed}");
        assert!(flock.critters().iter().all(|c| c.fits(&map)), "seed {seed}");
    }
    assert!(buried > 20, "{buried}");
}
