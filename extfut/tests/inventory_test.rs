mod common;

use extfut::combat::Stats;
use extfut::critter::{CRITTER_STATS, Critter, Flock};
use extfut::enemy::Horde;
use extfut::ground::{Ground, PICK_REACH, Pile};
use extfut::inventory::Inventory;
use extfut::item::{
    BRASS_BUTTON, CRACKED_CAULDRON, IRON_SCRAP, ItemKind, LEATHER_STRAP, MAX_STACK, Material,
    MaterialAmount, ODD_PEBBLE, PLANK, RAW_MEAT, SPOON, STACK_GRAMS,
};
use extfut::map::{CollapseParams, Map, MapParams, TilePos};
use extfut::player::{
    CARRY_BASE, CARRY_PER_STRENGTH, PLAYER_STATS, PLAYER_STRENGTH, Player, Used,
};

use common::FRAME;

/// Plenty of room for anything.
const ROOMY: u32 = 1_000_000;

fn counts(inventory: &Inventory) -> Vec<(&'static str, u32)> {
    inventory
        .stacks()
        .iter()
        .map(|stack| (stack.kind().name(), stack.count()))
        .collect()
}

/// A map with a dry floor tile that has room for `length` tiles eastwards.
fn open_stretch(length: i32) -> (Map, TilePos) {
    (0..300)
        .find_map(|seed| {
            let map = Map::generate(seed, &MapParams::default());
            let start = map.tiles().map(|(pos, _)| pos).find(|&pos| {
                (-1..=length).all(|dx| {
                    (-1..=1).all(|dy| {
                        let near = pos.offset(dx, dy);
                        map.is_passable(near) && map.cover(near).is_none()
                    })
                })
            })?;
            Some((map, start))
        })
        .expect("no open stretch")
}

fn on(pos: TilePos) -> (f32, f32) {
    (pos.x as f32, pos.y as f32)
}

/// Walks the player `seconds` due east or west, picking up as they go.
fn stroll(map: &Map, player: &mut Player, ground: &mut Ground, east: f32, seconds: f32) {
    for _ in 0..(seconds / FRAME).round() as u32 {
        player.walk(map, east, 0.0, FRAME);
        ground.collect(map, player);
    }
}

#[test]
fn things_weigh_what_they_are_made_of_and_their_bulk() {
    assert_eq!(SPOON.grams(), 40);
    assert_eq!(RAW_MEAT.grams(), 250);
    assert_eq!(ODD_PEBBLE.grams(), 120);
    assert!(ODD_PEBBLE.materials().is_empty());
    const HILT: ItemKind = ItemKind::new(
        "hilt",
        5,
        &[
            MaterialAmount::new(Material::Brass, 60),
            MaterialAmount::new(Material::Leather, 30),
        ],
    )
    .with_bulk(10);
    assert_eq!(HILT.grams(), 100);
    // Nothing weighs nothing.
    assert_eq!(ItemKind::new("mote", 0, &[]).grams(), 1);
}

#[test]
fn the_heavier_the_fewer_to_a_stack() {
    let limits = [
        (&BRASS_BUTTON, MAX_STACK),
        (&SPOON, MAX_STACK),
        (&ODD_PEBBLE, 41),
        (&LEATHER_STRAP, 33),
        (&RAW_MEAT, 20),
        (&IRON_SCRAP, 10),
        (&PLANK, 5),
        (&CRACKED_CAULDRON, 1),
    ];
    for (kind, limit) in limits {
        assert_eq!(kind.stack_limit(), limit, "{}", kind.name());
        assert!(limit == 1 || limit * kind.grams() <= STACK_GRAMS);
    }
    // Heavier than a whole stack is allowed to be, it still goes in one.
    const ANVIL: ItemKind = ItemKind::new("anvil", 9, &[]).stacking().with_bulk(60_000);
    assert_eq!(ANVIL.stack_limit(), 1);
}

#[test]
fn what_does_not_stack_never_does_however_light() {
    const GLOVE: ItemKind = ItemKind::new("glove", 3, &[MaterialAmount::new(Material::Leather, 90)]);
    assert!(!GLOVE.stacks());
    assert_eq!(GLOVE.stack_limit(), 1);
    let mut inventory = Inventory::new();
    assert_eq!(inventory.add(&GLOVE, 3, ROOMY), 3);
    assert_eq!(counts(&inventory), [("glove", 1); 3]);
    assert_eq!(inventory.count(&GLOVE), 3);
}

#[test]
fn stacks_fill_up_before_new_ones_are_started() {
    let mut inventory = Inventory::new();
    assert_eq!(inventory.add(&RAW_MEAT, 15, ROOMY), 15);
    assert_eq!(inventory.add(&PLANK, 2, ROOMY), 2);
    assert_eq!(inventory.add(&RAW_MEAT, 30, ROOMY), 30);
    let expected = [("raw meat", 20), ("plank", 2), ("raw meat", 20), ("raw meat", 5)];
    assert_eq!(counts(&inventory), expected);
    assert_eq!(inventory.count(&RAW_MEAT), 45);
    assert_eq!(inventory.grams(), 45 * 250 + 2 * 900);

    // A gap further up is filled first.
    assert!(inventory.remove(0, 4).is_some());
    inventory.add(&RAW_MEAT, 6, ROOMY);
    let expected = [("raw meat", 20), ("plank", 2), ("raw meat", 20), ("raw meat", 7)];
    assert_eq!(counts(&inventory), expected);
}

#[test]
fn only_as_much_is_taken_as_there_is_room_for() {
    let mut inventory = Inventory::new();
    assert_eq!(inventory.add(&IRON_SCRAP, 8, 1_999), 3);
    assert_eq!(inventory.grams(), 1_500);
    assert_eq!(inventory.add(&IRON_SCRAP, 8, 499), 0);
    assert_eq!(inventory.add(&IRON_SCRAP, 1, 500), 1);
    assert_eq!(inventory.add(&PLANK, 0, ROOMY), 0);
    assert_eq!(counts(&inventory), [("iron scrap", 4)]);
}

#[test]
fn removing_takes_no_more_than_there_is() {
    let mut inventory = Inventory::new();
    inventory.add(&SPOON, 5, ROOMY);
    inventory.add(&PLANK, 1, ROOMY);
    assert_eq!(inventory.remove(0, 0), None);
    assert_eq!(inventory.remove(2, 1), None);
    assert_eq!(inventory.remove(0, 2).unwrap().count(), 2);
    assert_eq!(counts(&inventory), [("spoon", 3), ("plank", 1)]);
    assert_eq!(inventory.remove(0, u32::MAX).unwrap().count(), 3);
    assert_eq!(counts(&inventory), [("plank", 1)]);
    inventory.remove(0, 1);
    assert!(inventory.is_empty() && inventory.grams() == 0);
}

#[test]
fn strength_sets_how_much_can_be_carried() {
    let mut player = Player::at(TilePos::new(0, 0));
    assert_eq!(player.capacity(), CARRY_BASE + CARRY_PER_STRENGTH * PLAYER_STRENGTH);
    player.set_strength(1);
    let weak = player.capacity();
    player.set_strength(100);
    assert_eq!(player.capacity(), weak + 99 * CARRY_PER_STRENGTH);

    player.set_strength(PLAYER_STRENGTH);
    let fits = player.capacity() / IRON_SCRAP.grams();
    assert_eq!(player.pick_up(&IRON_SCRAP, 1_000), fits);
    assert!(player.inventory().grams() <= player.capacity());
    assert_eq!(player.pick_up(&IRON_SCRAP, 1), 0);

    // Growing weaker loses nothing, but there is no taking more.
    player.set_strength(1);
    assert_eq!(player.inventory().count(&IRON_SCRAP), fits);
    assert_eq!(player.pick_up(&BRASS_BUTTON, 1), 0);
    player.set_strength(PLAYER_STRENGTH + 1);
    assert_eq!(player.pick_up(&BRASS_BUTTON, 1), 1);
}

#[test]
fn food_is_eaten_one_at_a_time_and_only_when_hurt() {
    let mut player = Player::at(TilePos::new(0, 0));
    player.pick_up(&RAW_MEAT, 3);
    player.pick_up(&SPOON, 1);
    assert_eq!(player.use_item(0), Some(Used::NotHurt));
    assert_eq!(player.use_item(1), Some(Used::Useless));
    assert_eq!(player.use_item(2), None);
    assert_eq!(player.inventory().count(&RAW_MEAT), 3);

    let heals = RAW_MEAT.heals();
    player.hurt(heals + 5);
    let ate = |healed| Some(Used::Ate { kind: &RAW_MEAT, healed });
    assert_eq!(player.use_item(0), ate(heals));
    assert_eq!(player.inventory().count(&RAW_MEAT), 2);
    // Never past what they started with.
    assert_eq!(player.use_item(0), ate(5));
    assert_eq!(player.hit_points(), PLAYER_STATS.hit_points);
    player.hurt(1);
    assert_eq!(player.use_item(0), ate(1));
    // The last one gone, the stack goes too.
    assert_eq!(counts(player.inventory()), [("spoon", 1)]);
}

#[test]
fn the_dead_take_use_and_drop_nothing() {
    let (map, start) = open_stretch(3);
    let mut player = Player::at(start);
    player.pick_up(&RAW_MEAT, 2);
    player.hurt(u32::MAX);
    let mut ground = Ground::default();
    ground.put(Pile::new(&SPOON, 1, on(start)));
    assert!(ground.collect(&map, &mut player).is_empty());
    assert_eq!(player.pick_up(&SPOON, 1), 0);
    assert_eq!(player.use_item(0), None);
    assert_eq!(player.remove_items(0, 1), None);
    assert!(!ground.drop_from(&mut player, 0, 1));
    assert_eq!(counts(player.inventory()), [("raw meat", 2)]);
    assert_eq!(ground.piles().len(), 1);
}

#[test]
fn walking_onto_things_picks_them_up() {
    let (map, start) = open_stretch(6);
    let mut player = Player::at(start);
    let mut ground = Ground::default();
    ground.put(Pile::new(&SPOON, 4, on(start.offset(2, 0))));
    ground.put(Pile::new(&PLANK, 1, on(start.offset(4, 0))));
    assert!(ground.collect(&map, &mut player).is_empty());
    stroll(&map, &mut player, &mut ground, 1.0, 1.0);
    assert!(ground.piles().is_empty());
    assert_eq!(counts(player.inventory()), [("spoon", 4), ("plank", 1)]);
}

#[test]
fn what_is_too_heavy_stays_and_is_offered_again_only_after_leaving() {
    let (map, start) = open_stretch(4);
    let mut player = Player::at(start);
    player.set_strength(1);
    let fits = player.capacity() / IRON_SCRAP.grams();
    let mut ground = Ground::default();
    ground.put(Pile::new(&IRON_SCRAP, fits + 3, on(start)));
    let pickups = ground.collect(&map, &mut player);
    assert_eq!(pickups.len(), 1);
    assert_eq!((pickups[0].taken, pickups[0].left), (fits, 3));
    assert_eq!(ground.piles()[0].count, 3);

    // Said once, not every frame, even with room made since.
    player.remove_items(0, 2);
    for _ in 0..10 {
        assert!(ground.collect(&map, &mut player).is_empty());
    }
    player.move_to(start.offset(3, 0));
    ground.collect(&map, &mut player);
    player.move_to(start);
    let pickups = ground.collect(&map, &mut player);
    assert_eq!((pickups[0].taken, pickups[0].left), (2, 1));
}

#[test]
fn dropped_things_stay_until_come_back_for() {
    let (map, start) = open_stretch(6);
    let mut player = Player::at(start);
    player.pick_up(&SPOON, 5);
    let mut ground = Ground::default();
    assert!(!ground.drop_from(&mut player, 1, 1));
    assert!(!ground.drop_from(&mut player, 0, 0));
    assert!(ground.drop_from(&mut player, 0, 2));
    assert!(ground.drop_from(&mut player, 0, 1));
    // Both lots in the one pile at their feet.
    assert_eq!(ground.piles().len(), 1);
    assert_eq!(ground.piles()[0].count, 3);
    assert_eq!(ground.piles()[0].at, player.position());
    for _ in 0..30 {
        assert!(ground.collect(&map, &mut player).is_empty());
    }
    stroll(&map, &mut player, &mut ground, 1.0, 0.5);
    assert_eq!(player.inventory().count(&SPOON), 2);
    stroll(&map, &mut player, &mut ground, -1.0, 0.5);
    assert_eq!(player.inventory().count(&SPOON), 5);
    assert!(ground.piles().is_empty());
}

#[test]
fn piles_of_a_kind_merge_only_when_close_and_fitting() {
    let mut ground = Ground::default();
    ground.put(Pile::new(&PLANK, 3, (0.0, 0.0)));
    ground.put(Pile::new(&PLANK, 2, (0.2, 0.0)));
    assert_eq!(ground.piles().len(), 1);
    // Full, of another kind, or elsewhere.
    ground.put(Pile::new(&PLANK, 1, (0.0, 0.0)));
    ground.put(Pile::new(&SPOON, 1, (0.0, 0.0)));
    ground.put(Pile::new(&SPOON, 1, (1.0, 0.0)));
    ground.put(Pile::new(&CRACKED_CAULDRON, 1, (5.0, 0.0)));
    ground.put(Pile::new(&CRACKED_CAULDRON, 1, (5.0, 0.0)));
    ground.put(Pile::new(&SPOON, 0, (9.0, 0.0)));
    assert_eq!(ground.piles().len(), 6);
}

#[test]
fn loot_is_scattered_on_dry_floor_away_from_the_way_in() {
    let mut kinds = std::collections::BTreeSet::new();
    let mut total = 0;
    for seed in 0..40 {
        let map = Map::generate(seed, &MapParams::default());
        let ground = Ground::scatter(&map, seed, 40);
        let way_in = Player::spawn(&map).tile();
        total += ground.piles().len();
        let mut taken = std::collections::HashSet::new();
        for pile in ground.piles() {
            let tile = pile.tile();
            assert!(map.is_passable(tile) && map.cover(tile).is_none(), "seed {seed}");
            assert!(taken.insert(tile), "seed {seed}: two on {tile:?}");
            let off = tile.x.abs_diff(way_in.x).max(tile.y.abs_diff(way_in.y));
            assert!(off > 1, "seed {seed}");
            assert!((1..=pile.kind.stack_limit()).contains(&pile.count), "seed {seed}");
            kinds.insert(pile.kind.name());
        }
        let again = Ground::scatter(&map, seed, 40);
        let places = |ground: &Ground| -> Vec<_> {
            ground.piles().iter().map(|p| (p.kind.name(), p.count, p.at)).collect()
        };
        assert_eq!(places(&ground), places(&again));
    }
    assert!(total > 1500, "{total}");
    assert!(kinds.len() == 13 && kinds.contains("cracked cauldron"), "{kinds:?}");
    assert!(kinds.contains("fishing rod"), "rods lie about too: {kinds:?}");
    assert!(kinds.contains("treasure map"), "maps lie about too: {kinds:?}");
}

#[test]
fn buried_things_wait_to_be_dug_out() {
    let mut tried = 0;
    for seed in 0..60 {
        let params = MapParams {
            collapses: CollapseParams { count: 0, ..CollapseParams::default() },
            ..MapParams::default()
        };
        let mut map = Map::generate(seed, &params);
        let Some(threat) = map.threaten_collapse(seed, &CollapseParams::default(), None, 0) else {
            continue;
        };
        let tiles = threat.tiles().to_vec();
        map.tick(1);
        let Some(&buried) = tiles.iter().find(|&&pos| map.rubble(pos).is_some()) else {
            continue;
        };
        tried += 1;
        let mut ground = Ground::default();
        ground.put(Pile::new(&SPOON, 1, on(buried)));
        let mut player = Player::at(buried);
        assert!(ground.collect(&map, &mut player).is_empty(), "seed {seed}");
        assert_eq!(ground.piles().len(), 1);
        map.dig(buried, u32::MAX);
        assert_eq!(ground.collect(&map, &mut player).len(), 1, "seed {seed}");
    }
    assert!(tried > 20, "{tried}");
}

#[test]
fn a_killed_critter_ends_up_in_the_pack() {
    let (map, start) = open_stretch(5);
    let mut player = Player::at(start);
    let attack = CRITTER_STATS.hit_points;
    player.set_stats(Stats { attack, melee_range: 1.0, ..PLAYER_STATS });
    let mut flock = Flock::default();
    flock.add(Critter::at(start.offset(1, 0), 1));
    let mut horde = Horde::default();
    let mut ground = Ground::default();
    horde.fight_with(&map, &mut player, &mut flock, true, FRAME);
    for remains in flock.take_remains() {
        ground.put(remains);
    }
    assert_eq!(ground.piles().len(), 1);
    // Too far off to take from where the blow was struck.
    let at = ground.piles()[0].at;
    assert!(at.0 - player.position().0 > PICK_REACH);
    assert!(ground.collect(&map, &mut player).is_empty());
    stroll(&map, &mut player, &mut ground, 1.0, 0.3);
    assert_eq!(player.inventory().count(&RAW_MEAT), 1);
    assert!(ground.piles().is_empty());
}
