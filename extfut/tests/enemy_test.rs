mod common;

use extfut::enemy::{CHASE_SPEED, CONTACT, ENEMY_RADIUS, Enemy, Horde, Mood, NOTICE_STEPS};
use extfut::map::{CollapseParams, Map, MapParams, PropParams, RiverParams, TilePos};
use extfut::player::{PLAYER_RADIUS, Player, WALK_SPEED};
use extfut::rng::Rng;

use common::FRAME;

fn busy() -> MapParams {
    MapParams {
        twist_noise: 80,
        river: RiverParams { chance_percent: 100, ..RiverParams::default() },
        props: PropParams { count: 30 },
        collapses: CollapseParams { count: 5, ..CollapseParams::default() },
        ..MapParams::default()
    }
}

fn gap(enemy: &Enemy, player: &Player) -> f32 {
    let (a, b) = (enemy.position(), player.position());
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Runs frames with the player standing still, unless shoved.
fn wait(horde: &mut Horde, map: &Map, player: &mut Player, seconds: f32) {
    for _ in 0..(seconds / FRAME) as u32 {
        horde.update(map, player, (0.0, 0.0), FRAME);
    }
}

/// A tile `steps` along the way from the player to the furthest location.
fn along_the_way(map: &Map, player: &Player, steps: usize) -> Option<TilePos> {
    map.locations()
        .iter()
        .filter_map(|location| common::path(map, player.tile(), location.anchor()))
        .find(|way| way.len() > steps)
        .map(|way| way[steps])
}

#[test]
fn enemies_start_apart_on_dry_floor_away_from_the_way_in() {
    for seed in 0..60 {
        let map = Map::generate(seed, &busy());
        let horde = Horde::spawn(&map, seed, 12);
        assert!(horde.enemies().len() >= 8, "seed {seed}: {}", horde.enemies().len());
        for (index, enemy) in horde.enemies().iter().enumerate() {
            assert!(enemy.fits(&map));
            assert_eq!(enemy.mood(), Mood::Wandering);
            assert_eq!(map.cover(enemy.tile()), None);
            assert!(!map.locations()[0].cells().any(|cell| cell == enemy.tile()));
            for other in &horde.enemies()[..index] {
                let (a, b) = (enemy.tile(), other.tile());
                assert!(a.x.abs_diff(b.x).max(a.y.abs_diff(b.y)) >= 3, "seed {seed}");
            }
        }
    }
}

#[test]
fn the_same_seed_brings_the_same_enemies_doing_the_same_things() {
    let map = Map::generate(5, &busy());
    let run = || {
        let mut player = Player::spawn(&map);
        let mut horde = Horde::spawn(&map, 9, 10);
        wait(&mut horde, &map, &mut player, 5.0);
        horde.enemies().iter().map(Enemy::position).collect::<Vec<_>>()
    };
    assert_eq!(run(), run());
}

#[test]
fn enemies_never_leave_open_ground() {
    for seed in 0..25 {
        let map = Map::generate(seed, &busy());
        let mut horde = Horde::spawn(&map, seed, 20);
        let mut player = Player::spawn(&map);
        let mut rng = Rng::new(seed);
        for frame in 0..1500 {
            // The player blunders about, changing direction now and then.
            if frame % 40 == 0 {
                rng = Rng::new(rng.next_u64());
            }
            let mut heading = rng.clone();
            let (dx, dy) = (heading.range(-1, 1) as f32, heading.range(-1, 1) as f32);
            horde.update(&map, &mut player, (dx, dy), FRAME);
            assert!(player.fits(&map), "seed {seed} player at {:?}", player.position());
            for enemy in horde.enemies() {
                assert!(enemy.fits(&map), "seed {seed} at {:?}", enemy.position());
            }
        }
    }
}

#[test]
fn an_enemy_close_by_foot_comes_for_the_player() {
    let mut tried = 0;
    for seed in 0..60 {
        let map = Map::generate(seed, &busy());
        let mut player = Player::spawn(&map);
        let Some(start) = along_the_way(&map, &player, 8) else {
            continue;
        };
        tried += 1;
        let mut horde = Horde::default();
        horde.add(Enemy::at(start, seed));
        wait(&mut horde, &map, &mut player, 12.0);
        let enemy = &horde.enemies()[0];
        assert_eq!(enemy.mood(), Mood::Chasing, "seed {seed}");
        let distance = gap(enemy, &player);
        assert!(distance <= CONTACT + 0.05, "seed {seed}: stopped {distance} short");
        // But not on top of them.
        assert!(distance >= ENEMY_RADIUS + PLAYER_RADIUS - 0.01, "seed {seed}: {distance}");
    }
    assert!(tried > 40, "{tried}");
}

#[test]
fn a_far_off_enemy_pays_no_attention() {
    for seed in 0..40 {
        let map = Map::generate(seed, &busy());
        let mut player = Player::spawn(&map);
        // Diagonal steps make ways shorter, but never by as much as half.
        let Some(start) = along_the_way(&map, &player, 2 * NOTICE_STEPS as usize + 6) else {
            continue;
        };
        let mut horde = Horde::default();
        horde.add(Enemy::at(start, seed));
        horde.update(&map, &mut player, (0.0, 0.0), FRAME);
        assert_eq!(horde.enemies()[0].mood(), Mood::Wandering, "seed {seed}");
    }
}

#[test]
fn the_player_can_outrun_them() {
    const { assert!(CHASE_SPEED < WALK_SPEED) };
    let map = Map::generate(3, &MapParams::default());
    let mut player = Player::spawn(&map);
    let far = map.locations().iter().map(|location| location.anchor()).max_by_key(|pos| {
        common::path(&map, player.tile(), *pos).map_or(0, |way| way.len())
    });
    let way = common::path(&map, player.tile(), far.unwrap()).unwrap();
    assert!(way.len() > 40);
    let mut horde = Horde::default();
    horde.add(Enemy::at(way[0], 1));
    for &tile in &way[1..] {
        for _ in 0..120 {
            let (x, y) = player.position();
            let (dx, dy) = (tile.x as f32 - x, tile.y as f32 - y);
            if dx.hypot(dy) <= 0.3 {
                break;
            }
            let heading = (dx / dx.hypot(dy), dy / dx.hypot(dy));
            horde.update(&map, &mut player, heading, FRAME);
        }
    }
    assert_eq!(horde.enemies()[0].mood(), Mood::Wandering);
}

#[test]
fn enemies_crowding_the_player_do_not_stack_up() {
    for seed in 0..20 {
        let map = Map::generate(seed, &MapParams::default());
        let mut player = Player::spawn(&map);
        let mut horde = Horde::default();
        for steps in 3..8 {
            let start = along_the_way(&map, &player, steps).unwrap();
            horde.add(Enemy::at(start, steps as u64));
        }
        wait(&mut horde, &map, &mut player, 8.0);
        let enemies = horde.enemies();
        for (index, enemy) in enemies.iter().enumerate() {
            assert!(enemy.fits(&map));
            assert!(gap(enemy, &player) > 0.6, "seed {seed}: {}", gap(enemy, &player));
            for other in &enemies[..index] {
                let (a, b) = (enemy.position(), other.position());
                let apart = (a.0 - b.0).hypot(a.1 - b.1);
                assert!(apart > 0.5, "seed {seed}: {apart}");
            }
        }
    }
}

#[test]
fn falling_rocks_push_enemies_out_of_the_way() {
    let mut caught = 0;
    for seed in 0..40 {
        let mut map = Map::generate(seed, &MapParams::default());
        let params = CollapseParams::default();
        let Some(threat) = map.threaten_collapse(seed, &params, None, 500) else {
            continue;
        };
        let mut horde = Horde::default();
        for &tile in &threat.tiles().to_vec() {
            horde.add(Enemy::at(tile, 1));
        }
        let count = horde.enemies().len();
        map.tick(500);
        horde.get_clear(&map);
        assert_eq!(horde.enemies().len(), count);
        assert!(horde.enemies().iter().all(|enemy| enemy.fits(&map)), "seed {seed}");
        caught += count;
    }
    assert!(caught > 30, "{caught}");
}
