mod common;

use extfut::enemy::{CONTACT, ENEMY_RADIUS, Enemy, Horde, ORDINARY_STRENGTH};
use extfut::map::{CollapseParams, Map, MapParams, PropParams, RiverParams, TilePos};
use extfut::player::{PLAYER_RADIUS, PLAYER_STRENGTH, Player, WALK_SPEED};
use extfut::rng::Rng;
use extfut::strength::{MAX_STRENGTH, OVERPOWERING, give_way};

use common::FRAME;

/// Far enough apart that bodies merely touch.
const TOUCHING: f32 = PLAYER_RADIUS + ENEMY_RADIUS;
/// A strength nobody fresh can budge.
const BRUTE: u32 = PLAYER_STRENGTH * OVERPOWERING;
/// A strength that is no obstacle to somebody fresh.
const RUNT: u32 = PLAYER_STRENGTH / OVERPOWERING;

fn gap(player: &Player, enemy: &Enemy) -> f32 {
    let (a, b) = (player.position(), enemy.position());
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn run(horde: &mut Horde, map: &Map, player: &mut Player, heading: (f32, f32), seconds: f32) {
    for _ in 0..(seconds / FRAME).round() as u32 {
        horde.update(map, player, heading, FRAME);
    }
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

/// Corridors one tile wide, with a straight run of `length` tiles eastwards.
fn narrow_stretch(length: i32) -> (Map, TilePos) {
    let params = MapParams { corridor_width: 1, ..MapParams::default() };
    (0..300)
        .find_map(|seed| {
            let map = Map::generate(seed, &params);
            let start = map.tiles().map(|(pos, _)| pos).find(|&pos| {
                (0..length).all(|dx| {
                    let here = pos.offset(dx, 0);
                    map.is_passable(here)
                        && !map.is_passable(here.offset(0, -1))
                        && !map.is_passable(here.offset(0, 1))
                })
            })?;
            Some((map, start))
        })
        .expect("no narrow stretch")
}

/// Pushes east for half a second at an enemy just ahead, and says how far the
/// player and the enemy got.
fn shove(own: u32, other: u32) -> (f32, f32) {
    let (map, start) = open_stretch(6);
    let mut player = Player::at(start);
    player.set_strength(own);
    let mut horde = Horde::default();
    horde.add(Enemy::at(start.offset(1, 0), 1).with_strength(other));
    // Lets the enemy come up to where it likes to stand.
    run(&mut horde, &map, &mut player, (0.0, 0.0), 1.0);
    let (from, enemy_from) = (player.position().0, horde.enemies()[0].position().0);
    run(&mut horde, &map, &mut player, (1.0, 0.0), 0.5);
    (player.position().0 - from, horde.enemies()[0].position().0 - enemy_from)
}

#[test]
fn shares_of_a_shove_go_by_strength() {
    for a in 1..=MAX_STRENGTH {
        assert_eq!(give_way(a, a), 0.5);
        for b in 1..=MAX_STRENGTH {
            let share = give_way(a, b);
            assert!((0.0..=1.0).contains(&share));
            assert!((share + give_way(b, a) - 1.0).abs() < 0.0001, "{a} against {b}");
            // The stronger the other side, the more one gives way.
            if b < MAX_STRENGTH {
                assert!(give_way(a, b + 1) >= share);
            }
            assert_eq!(share == 0.0, a >= b * OVERPOWERING, "{a} against {b}");
            assert_eq!(share == 1.0, b >= a * OVERPOWERING, "{a} against {b}");
        }
    }
}

#[test]
fn the_stronger_the_enemy_the_slower_it_is_pushed() {
    let alone = WALK_SPEED * 0.5;
    let touch = CONTACT - TOUCHING;
    let mut last = f32::INFINITY;
    for strength in [RUNT, 6, ORDINARY_STRENGTH, 16, 22, BRUTE] {
        let (player, enemy) = shove(PLAYER_STRENGTH, strength);
        // Free until they touch, then at the share the enemy gives way to.
        let expected = touch + (alone - touch) * give_way(strength, PLAYER_STRENGTH);
        assert!((player - expected).abs() < 0.05, "{strength}: {player} not {expected}");
        assert!((enemy - (player - touch)).abs() < 0.05, "{strength}: enemy {enemy}");
        assert!(player < last, "{strength}: {player}");
        last = player;
    }
}

#[test]
fn a_feeble_enemy_is_no_obstacle_and_a_brute_cannot_be_budged() {
    let (player, _) = shove(PLAYER_STRENGTH, RUNT);
    assert!((player - WALK_SPEED * 0.5).abs() < 0.01, "{player}");
    let (player, brute) = shove(PLAYER_STRENGTH, BRUTE);
    assert_eq!(brute, 0.0);
    assert!((player - (CONTACT - TOUCHING)).abs() < 0.03, "{player}");
    // Somebody strong enough pushes the same brute about with ease.
    let (player, brute) = shove(BRUTE * OVERPOWERING, BRUTE);
    assert!(player > 2.4 && brute > 2.0, "{player} {brute}");
}

#[test]
fn two_in_a_row_are_harder_to_push_than_one() {
    let (map, start) = open_stretch(7);
    let pushed = |count: i32| {
        let mut player = Player::at(start);
        let mut horde = Horde::default();
        for n in 1..=count {
            horde.add(Enemy::at(start.offset(n, 0), n as u64));
        }
        run(&mut horde, &map, &mut player, (1.0, 0.0), 0.8);
        player.position().0
    };
    assert!(pushed(1) > pushed(2) + 0.2, "{} {}", pushed(1), pushed(2));
}

#[test]
fn a_brute_stands_firm_however_it_is_pushed() {
    let params = MapParams {
        twist_noise: 80,
        river: RiverParams { chance_percent: 100, ..RiverParams::default() },
        props: PropParams { count: 30 },
        collapses: CollapseParams { count: 5, ..CollapseParams::default() },
        ..MapParams::default()
    };
    let mut held = 0;
    for seed in 0..30 {
        let map = Map::generate(seed, &params);
        let open: Vec<TilePos> =
            map.tiles().map(|(pos, _)| pos).filter(|&pos| map.is_passable(pos)).collect();
        let mut rng = Rng::new(seed);
        for round in 0..30 {
            let at = open[rng.range(0, open.len() as i32 - 1) as usize];
            let (dx, dy) = [(1, 0), (0, 1), (-1, 0), (0, -1)][rng.range(0, 3) as usize];
            if !map.is_passable(at.offset(dx, dy)) {
                continue;
            }
            let mut player = Player::at(at);
            let mut horde = Horde::default();
            horde.add(Enemy::at(at.offset(dx, dy), round).with_strength(BRUTE));
            // Push at it, veering to one side or the other now and then.
            let mut veer = 0.0;
            for frame in 0..120 {
                if frame % 15 == 0 {
                    veer = rng.range(-10, 10) as f32 / 10.0;
                }
                let before = horde.enemies()[0].position();
                let was_near = gap(&player, &horde.enemies()[0]) <= CONTACT;
                let (x, y) = player.position();
                let (towards_x, towards_y) = (before.0 - x, before.1 - y);
                let heading = (towards_x - veer * towards_y, towards_y + veer * towards_x);
                horde.update(&map, &mut player, heading, FRAME);

                let brute = &horde.enemies()[0];
                let distance = gap(&player, brute);
                assert!(player.fits(&map) && brute.fits(&map), "seed {seed}");
                assert!(distance > TOUCHING - 0.021, "seed {seed} round {round}: {distance}");
                // Close enough to stay put of its own accord, so only a push
                // could move it.
                if was_near && distance <= CONTACT {
                    assert_eq!(brute.position(), before, "seed {seed} round {round}");
                    held += 1;
                }
            }
        }
    }
    assert!(held > 20_000, "{held}");
}

#[test]
fn a_brute_in_a_narrow_way_cannot_be_got_past() {
    let (map, start) = narrow_stretch(6);
    for sideways in [-1.0, -0.3, 0.0, 0.3, 1.0] {
        let mut player = Player::at(start.offset(1, 0));
        let mut horde = Horde::default();
        horde.add(Enemy::at(start.offset(3, 0), 1).with_strength(BRUTE));
        run(&mut horde, &map, &mut player, (1.0, sideways), 4.0);
        let brute = &horde.enemies()[0];
        let behind = brute.position().0 - player.position().0;
        assert!(behind > TOUCHING - 0.021, "{sideways}: {behind}");
        // While anything weaker can be shoved along it.
        let mut player = Player::at(start.offset(1, 0));
        let mut horde = Horde::default();
        horde.add(Enemy::at(start.offset(3, 0), 1));
        run(&mut horde, &map, &mut player, (1.0, 0.0), 1.0);
        assert!(player.position().0 > start.x as f32 + 2.5);
    }
}

#[test]
fn nobody_is_squashed_into_a_wall() {
    let mut tried = 0;
    for seed in 0..40 {
        let map = Map::generate(seed, &MapParams::default());
        // Three tiles in a row, hard against a wall to the west.
        let Some(wall) = map.tiles().map(|(pos, _)| pos).find(|&pos| {
            !map.is_passable(pos.offset(-1, 0))
                && (0..3).all(|dx| map.is_passable(pos.offset(dx, 0)))
        }) else {
            continue;
        };
        tried += 1;
        let mut player = Player::at(wall.offset(2, 0));
        let mut horde = Horde::default();
        horde.add(Enemy::at(wall, seed).with_strength(RUNT));
        run(&mut horde, &map, &mut player, (-1.0, 0.0), 2.0);
        let runt = &horde.enemies()[0];
        assert!(player.fits(&map) && runt.fits(&map), "seed {seed}");
        assert!(gap(&player, runt) > TOUCHING - 0.05, "seed {seed}: {}", gap(&player, runt));
    }
    assert!(tried > 30, "{tried}");
}

#[test]
fn enemies_come_in_all_strengths() {
    let (mut feeble, mut ordinary, mut brutes) = (0, 0, 0);
    for seed in 0..200 {
        let map = Map::generate(seed, &MapParams::default());
        for enemy in Horde::spawn(&map, seed, 10).enemies() {
            match enemy.strength() {
                s if s <= RUNT => feeble += 1,
                s if s >= BRUTE => brutes += 1,
                _ => ordinary += 1,
            }
        }
    }
    let all = feeble + ordinary + brutes;
    assert!(feeble * 20 > all && brutes * 20 > all, "{feeble} {ordinary} {brutes}");
    assert!(ordinary * 2 > all, "{feeble} {ordinary} {brutes}");
}

#[test]
fn strength_stays_within_bounds_and_with_the_player() {
    let mut map = Map::generate(2, &MapParams::default());
    let mut player = Player::spawn(&map);
    assert_eq!(player.strength(), PLAYER_STRENGTH);
    player.set_strength(0);
    assert_eq!(player.strength(), 1);
    player.set_strength(u32::MAX);
    assert_eq!(player.strength(), MAX_STRENGTH);
    assert_eq!(Enemy::at(player.tile(), 1).with_strength(0).strength(), 1);

    // Being moved out from under fallen rocks changes nothing about them.
    let params = CollapseParams::default();
    let tile = map.threaten_collapse(1, &params, None, 0).unwrap().tiles()[0];
    let mut player = Player::at(tile);
    player.set_strength(42);
    map.tick(1);
    assert!(player.get_clear(&map));
    assert_eq!(player.strength(), 42);
}
