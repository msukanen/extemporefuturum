mod common;

use extfut::critter::{Critter, Flock};
use extfut::enemy::{Enemy, Horde};
use extfut::item::{
    BRASS_BUTTON, CRACKED_CAULDRON, DRIED_MEAT, IRON_SCRAP, ODD_PEBBLE, PLANK, SPOON,
};
use extfut::map::{Cover, Map, MapParams, RiverParams, Tile, TilePos};
use extfut::player::{PLAYER_RADIUS, Player};
use extfut::rng::Rng;
use extfut::trade::{
    ARRIVAL_DISTANCE, AWAY, ENEMY_BERTH, FIRST_VISIT, LEAVING_SOON, MARKUP, NoDeal, News, PURSE,
    STAY, TRADE_REACH, TRADER_CARRY, TRADER_RADIUS, Trader, Visits, price_asked, price_paid,
};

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

/// A player and a trader beside each other.
fn counter() -> (Map, Player, Trader) {
    let (map, start) = open_stretch(3);
    (map, Player::at(start), Trader::at(start.offset(1, 0)))
}

fn apart(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Passes time a second at a time until there is news, giving the seconds taken.
fn wait_for(visits: &mut Visits, map: &Map, player: &Player, news: News) -> u32 {
    for second in 1..=1_000 {
        match visits.update(map, player, &[], false, 1.0) {
            Some(heard) if heard == news => return second,
            _ => {}
        }
    }
    panic!("no {news:?}");
}

#[test]
fn a_trader_asks_more_than_they_pay() {
    for kind in [&SPOON, &DRIED_MEAT, &IRON_SCRAP, &CRACKED_CAULDRON] {
        assert_eq!(price_paid(kind), kind.value());
        assert_eq!(price_asked(kind), MARKUP * kind.value());
        assert!(price_asked(kind) > price_paid(kind));
    }
    assert_eq!((price_paid(&ODD_PEBBLE), price_asked(&ODD_PEBBLE)), (0, 0));
}

#[test]
fn selling_moves_goods_one_way_and_money_the_other() {
    let (map, mut player, mut trader) = counter();
    player.pick_up(&IRON_SCRAP, 3);
    trader.set_coins(100);

    let deal = trader.player_sells(&map, &mut player, 0, 1).unwrap();
    assert_eq!((deal.kind, deal.count, deal.coins), (&IRON_SCRAP, 1, IRON_SCRAP.value()));
    assert_eq!(player.coins(), IRON_SCRAP.value());
    assert_eq!(trader.coins(), 100 - IRON_SCRAP.value());
    assert_eq!(player.inventory().count(&IRON_SCRAP), 2);
    assert_eq!(trader.sold().count(&IRON_SCRAP), 1);

    // More than there is means all of it.
    let deal = trader.player_sells(&map, &mut player, 0, u32::MAX).unwrap();
    assert_eq!(deal.count, 2);
    assert!(player.inventory().is_empty());
    assert_eq!(trader.sold().count(&IRON_SCRAP), 3);
    // None of it joins their own wares.
    assert!(trader.stock().is_empty());
    assert_eq!(player.coins() + trader.coins(), 100);
}

#[test]
fn buying_takes_from_a_stock_that_runs_out() {
    let (map, mut player, mut trader) = counter();
    assert_eq!(trader.add_stock(&DRIED_MEAT, 2), 2);
    let price = price_asked(&DRIED_MEAT);
    player.earn(10 * price);

    let deal = trader.player_buys(&map, &mut player, 0, 1).unwrap();
    assert_eq!((deal.count, deal.coins), (1, price));
    let deal = trader.player_buys(&map, &mut player, 0, u32::MAX).unwrap();
    assert_eq!(deal.count, 1);
    assert!(trader.stock().is_empty());
    assert_eq!(trader.player_buys(&map, &mut player, 0, 1), Err(NoDeal::Nothing));
    assert_eq!(player.inventory().count(&DRIED_MEAT), 2);
    assert_eq!(player.coins(), 8 * price);
    assert_eq!(trader.coins(), 2 * price);
}

#[test]
fn a_purse_goes_only_so_far() {
    let (map, mut player, mut trader) = counter();
    player.pick_up(&IRON_SCRAP, 5);
    let price = price_paid(&IRON_SCRAP);
    trader.set_coins(2 * price + 1);
    let deal = trader.player_sells(&map, &mut player, 0, u32::MAX).unwrap();
    assert_eq!(deal.count, 2);
    assert_eq!(trader.coins(), 1);
    assert_eq!(trader.player_sells(&map, &mut player, 0, 1), Err(NoDeal::TraderShort));
    assert_eq!(player.inventory().count(&IRON_SCRAP), 3);

    // The player's likewise.
    trader.add_stock(&IRON_SCRAP, 3);
    let asked = price_asked(&IRON_SCRAP);
    assert_eq!(player.coins(), 2 * price);
    let deal = trader.player_buys(&map, &mut player, 0, u32::MAX).unwrap();
    assert_eq!(deal.count, 2 * price / asked);
    assert_eq!(player.coins(), 2 * price % asked);
    assert_eq!(trader.player_buys(&map, &mut player, 0, 1), Err(NoDeal::PlayerShort));
}

#[test]
fn neither_pack_holds_more_than_it_can() {
    let (map, mut player, mut trader) = counter();
    let most = TRADER_CARRY / CRACKED_CAULDRON.grams();
    assert_eq!(trader.add_stock(&CRACKED_CAULDRON, most + 5), most);
    assert!(trader.stock().grams() <= TRADER_CARRY);
    trader.set_coins(100);
    player.pick_up(&CRACKED_CAULDRON, 1);
    assert_eq!(
        trader.player_sells(&map, &mut player, 0, 1),
        Err(NoDeal::TraderLoaded)
    );

    // The player's strength sets how much can be bought.
    player.earn(1_000);
    let room = (player.capacity() - player.inventory().grams()) / CRACKED_CAULDRON.grams();
    let deal = trader.player_buys(&map, &mut player, 0, 1);
    assert_eq!(deal.is_ok(), room > 0);
    while trader.player_buys(&map, &mut player, 0, 1).is_ok() {}
    assert_eq!(
        trader.player_buys(&map, &mut player, 0, 1),
        Err(NoDeal::PlayerLoaded)
    );
    assert!(player.inventory().grams() <= player.capacity());
    assert_eq!(
        player.inventory().count(&CRACKED_CAULDRON) + trader.stock().count(&CRACKED_CAULDRON),
        most + 1
    );
}

#[test]
fn partly_filled_stacks_are_traded_out_of_the_one_picked() {
    let (map, mut player, mut trader) = counter();
    let full = BRASS_BUTTON.stack_limit();
    player.pick_up(&BRASS_BUTTON, full + 3);
    trader.set_coins(1_000);
    let deal = trader.player_sells(&map, &mut player, 1, u32::MAX).unwrap();
    assert_eq!(deal.count, 3);
    assert_eq!(player.inventory().stacks().len(), 1);
    assert_eq!(player.inventory().stacks()[0].count(), full);
}

#[test]
fn what_is_worthless_is_not_traded() {
    let (map, mut player, mut trader) = counter();
    player.pick_up(&ODD_PEBBLE, 2);
    trader.set_coins(100);
    assert_eq!(trader.player_sells(&map, &mut player, 0, 1), Err(NoDeal::Worthless));
    // Not even given away for nothing.
    trader.add_stock(&ODD_PEBBLE, 1);
    assert_eq!(trader.player_buys(&map, &mut player, 0, 1), Err(NoDeal::Worthless));
    assert_eq!(player.inventory().count(&ODD_PEBBLE), 2);
}

#[test]
fn nothing_changes_hands_without_cause() {
    let (map, mut player, mut trader) = counter();
    player.pick_up(&PLANK, 2);
    player.earn(50);
    trader.set_coins(50);
    trader.add_stock(&SPOON, 2);
    for (index, count) in [(1, 1), (9, 1), (0, 0)] {
        assert_eq!(
            trader.player_sells(&map, &mut player, index, count),
            Err(NoDeal::Nothing)
        );
        assert_eq!(
            trader.player_buys(&map, &mut player, index, count),
            Err(NoDeal::Nothing)
        );
    }
    player.hurt(u32::MAX);
    assert_eq!(trader.player_sells(&map, &mut player, 0, 1), Err(NoDeal::Dead));
    assert_eq!(trader.player_buys(&map, &mut player, 0, 1), Err(NoDeal::Dead));
    assert_eq!((player.coins(), trader.coins()), (50, 50));
    assert_eq!(player.inventory().count(&PLANK), 2);
}

#[test]
fn trading_takes_being_close_by() {
    let (map, start) = open_stretch(4);
    let mut player = Player::at(start);
    player.pick_up(&PLANK, 1);
    let mut trader = Trader::at(start.offset(3, 0));
    trader.set_coins(50);
    assert!(!trader.in_reach(&map, &player), "{TRADE_REACH}");
    assert_eq!(trader.player_sells(&map, &mut player, 0, 1), Err(NoDeal::TooFar));
    player.move_to(start.offset(2, 0));
    assert!(trader.in_reach(&map, &player));
    assert!(trader.player_sells(&map, &mut player, 0, 1).is_ok());
}

#[test]
fn what_was_sold_can_be_had_back_for_the_same_money() {
    let (map, mut player, mut trader) = counter();
    player.pick_up(&IRON_SCRAP, 4);
    trader.set_coins(100);
    trader.player_sells(&map, &mut player, 0, u32::MAX).unwrap();
    let got = player.coins();

    let deal = trader.player_buys_back(&map, &mut player, 0, 1).unwrap();
    assert_eq!((deal.kind, deal.count, deal.coins), (&IRON_SCRAP, 1, price_paid(&IRON_SCRAP)));
    assert_eq!(player.coins(), got - deal.coins);
    assert_eq!(trader.sold().count(&IRON_SCRAP), 3);

    // No more than was sold, and then there is nothing left to have back.
    let deal = trader.player_buys_back(&map, &mut player, 0, u32::MAX).unwrap();
    assert_eq!(deal.count, 3);
    assert!(trader.sold().is_empty());
    assert_eq!(trader.player_buys_back(&map, &mut player, 0, 1), Err(NoDeal::Nothing));
    assert_eq!(player.inventory().count(&IRON_SCRAP), 4);
    assert_eq!((player.coins(), trader.coins()), (0, 100));
}

#[test]
fn what_was_sold_is_kept_apart_from_the_wares() {
    let (map, mut player, mut trader) = counter();
    trader.add_stock(&PLANK, 2);
    trader.set_coins(100);
    player.pick_up(&PLANK, 1);
    trader.player_sells(&map, &mut player, 0, 1).unwrap();
    assert_eq!(trader.stock().count(&PLANK), 2);
    assert_eq!(trader.sold().count(&PLANK), 1);
    assert_eq!(trader.grams(), 3 * PLANK.grams());

    // Theirs cost double, even of the same thing; the player's own do not.
    player.earn(100);
    let theirs = trader.player_buys(&map, &mut player, 0, 1).unwrap();
    let own = trader.player_buys_back(&map, &mut player, 0, 1).unwrap();
    assert_eq!(theirs.coins, price_asked(&PLANK));
    assert_eq!(own.coins, price_paid(&PLANK));
    // Having it back does not touch the wares.
    assert_eq!(trader.stock().count(&PLANK), 1);
}

#[test]
fn having_it_back_takes_money_room_and_being_there() {
    let (map, start) = open_stretch(4);
    let mut player = Player::at(start);
    let mut trader = Trader::at(start.offset(1, 0));
    trader.set_coins(100);
    player.pick_up(&CRACKED_CAULDRON, 1);
    trader.player_sells(&map, &mut player, 0, 1).unwrap();
    let price = price_paid(&CRACKED_CAULDRON);

    assert!(player.pay(1));
    assert_eq!(trader.player_buys_back(&map, &mut player, 0, 1), Err(NoDeal::PlayerShort));
    player.earn(1);

    player.pick_up(&IRON_SCRAP, u32::MAX);
    assert_eq!(trader.player_buys_back(&map, &mut player, 0, 1), Err(NoDeal::PlayerLoaded));

    player.move_to(start.offset(4, 0));
    assert_eq!(trader.player_buys_back(&map, &mut player, 0, 1), Err(NoDeal::TooFar));
    player.move_to(start);
    player.hurt(u32::MAX);
    assert_eq!(trader.player_buys_back(&map, &mut player, 0, 1), Err(NoDeal::Dead));
    assert_eq!(player.coins(), price);
    assert_eq!(trader.sold().count(&CRACKED_CAULDRON), 1);
}

#[test]
fn only_the_one_sold_to_knows_of_it() {
    let map = Map::generate(1, &MapParams::default());
    let mut player = Player::spawn(&map);
    let mut visits = Visits::new(1);
    assert!(visits.summon(&map, &player, &[]));
    player.pick_up(&SPOON, 3);
    let trader = visits.trader_mut().unwrap();
    trader.set_coins(100);
    trader.player_sells(&map, &mut player, 0, 2).unwrap();

    // Called over again, it is the same one.
    assert!(visits.summon(&map, &player, &[]));
    assert_eq!(visits.trader().unwrap().sold().count(&SPOON), 2);

    // The next one along has no idea.
    assert!(visits.dismiss());
    assert!(visits.summon(&map, &player, &[]));
    assert!(visits.trader().unwrap().sold().is_empty());
}

#[test]
fn paying_takes_having_it() {
    let (_, start) = open_stretch(2);
    let mut player = Player::at(start);
    assert_eq!(player.coins(), 0);
    player.earn(5);
    assert!(!player.pay(6));
    assert!(player.pay(5));
    assert_eq!(player.coins(), 0);
    player.earn(u32::MAX);
    player.earn(1);
    assert_eq!(player.coins(), u32::MAX);
}

#[test]
fn stocks_and_purses_vary_and_stay_within_bounds() {
    let (_, start) = open_stretch(2);
    let mut rng = Rng::new(1);
    let (mut bare, mut with_food, mut without_food) = (false, false, false);
    for _ in 0..500 {
        let trader = Trader::stocked(start, &mut rng, false);
        assert!((PURSE.0..=PURSE.1).contains(&trader.coins()));
        assert!(trader.stock().grams() <= TRADER_CARRY);
        assert!(trader.stock().stacks().iter().all(|stack| stack.kind().value() > 0));
        let food = trader.stock().stacks().iter().any(|stack| stack.kind().heals() > 0);
        with_food |= food;
        without_food |= !food;
        bare |= trader.stock().is_empty();
    }
    assert!(with_food && without_food && bare);
}

#[test]
fn a_trader_comes_by_now_and_then() {
    for seed in 0..10 {
        let map = Map::generate(seed, &MapParams::default());
        let player = Player::spawn(&map);
        let mut visits = Visits::new(seed);
        assert!(visits.trader().is_none());
        assert_eq!(visits.leaves_in(), None);

        let waited = wait_for(&mut visits, &map, &player, News::Arrived);
        assert!((FIRST_VISIT.0..=FIRST_VISIT.1).contains(&waited), "{waited}");
        let trader = visits.trader().unwrap();
        let pos = trader.tile();
        assert!(apart(trader.position(), player.position()) >= ARRIVAL_DISTANCE);
        // On open dry floor of a location.
        assert!(map.cover(pos).is_none());
        assert!(map.tiles().any(|(at, tile)| at == pos && tile == Tile::Room));
        for dy in -1..=1 {
            for dx in -1..=1 {
                assert!(map.is_passable(pos.offset(dx, dy)), "seed {seed}");
            }
        }

        let warned = wait_for(&mut visits, &map, &player, News::LeavingSoon);
        let left = visits.leaves_in().unwrap();
        assert!(left > 0.0 && left <= LEAVING_SOON);
        let stayed = warned + wait_for(&mut visits, &map, &player, News::Left);
        assert!((STAY.0..=STAY.1).contains(&stayed), "{stayed}");
        assert!(visits.trader().is_none());

        let gone = wait_for(&mut visits, &map, &player, News::Arrived);
        assert!((AWAY.0..=AWAY.1).contains(&gone), "{gone}");
    }
}

#[test]
fn a_trader_keeps_clear_of_enemies_on_arriving() {
    let map = Map::generate(3, &MapParams::default());
    let player = Player::spawn(&map);
    for seed in 0..20 {
        let enemies: Vec<(f32, f32)> =
            Horde::spawn(&map, seed, 8).enemies().iter().map(Enemy::position).collect();
        let mut visits = Visits::new(seed);
        for _ in 0..100 {
            visits.update(&map, &player, &enemies, false, 1.0);
        }
        if let Some(trader) = visits.trader() {
            let at = trader.position();
            assert!(enemies.iter().all(|&enemy| apart(enemy, at) >= ENEMY_BERTH));
        }
    }
}

#[test]
fn nobody_leaves_in_the_middle_of_trading() {
    let map = Map::generate(1, &MapParams::default());
    let player = Player::spawn(&map);
    let mut visits = Visits::new(1);
    assert!(visits.summon(&map, &player, &[]));
    let left = visits.leaves_in().unwrap();
    for _ in 0..1_000 {
        assert_eq!(visits.update(&map, &player, &[], true, 1.0), None);
    }
    assert_eq!(visits.leaves_in(), Some(left));
    for seconds in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert_eq!(visits.update(&map, &player, &[], false, seconds), None);
    }
    assert_eq!(visits.leaves_in(), Some(left));
}

#[test]
fn a_summoned_trader_comes_close_and_keeps_their_wares() {
    for seed in 0..20 {
        let map = Map::generate(seed, &MapParams::default());
        let mut player = Player::spawn(&map);
        let mut visits = Visits::new(seed);
        assert!(!visits.dismiss());
        assert!(visits.summon(&map, &player, &[]));
        let trader = visits.trader().unwrap();
        let first = trader.position();
        // Beside the player, not on top of them.
        assert!(apart(first, player.position()) >= PLAYER_RADIUS + TRADER_RADIUS);
        assert!(trader.in_reach(&map, &player), "seed {seed}: {first:?}");
        let (stock, coins) = (trader.stock().clone(), trader.coins());

        let far = map.locations().last().unwrap().cells().find(|&pos| map.is_passable(pos));
        player.move_to(far.unwrap());
        assert!(visits.summon(&map, &player, &[]));
        let trader = visits.trader().unwrap();
        assert_eq!((trader.stock(), trader.coins()), (&stock, coins));
        assert!(apart(trader.position(), player.position()) < apart(first, player.position()));
        assert!(visits.dismiss());
        assert!(visits.trader().is_none());
    }
}

#[test]
fn a_trader_buried_or_flooded_out_leaves() {
    let params = MapParams {
        river: RiverParams { chance_percent: 100, ..RiverParams::default() },
        ..MapParams::default()
    };
    let map = Map::generate(2, &params);
    let player = Player::spawn(&map);
    let wall = map.tiles().map(|(pos, _)| pos.offset(0, -40)).find(|&pos| !map.is_passable(pos));
    let water = map.tiles().map(|(pos, _)| pos).find(|&pos| {
        map.is_passable(pos) && map.cover(pos).is_some_and(Cover::is_water)
    });
    for spot in [wall.unwrap(), water.unwrap()] {
        let mut visits = Visits::new(2);
        visits.arrive(Trader::at(spot));
        // Even in the middle of trading.
        assert_eq!(visits.update(&map, &player, &[], true, FRAME), Some(News::Left));
        assert!(visits.trader().is_none());
    }
}

#[test]
fn everybody_goes_around_a_trader() {
    let (map, start) = open_stretch(4);
    let mut player = Player::at(start);
    let trader = Trader::at(start.offset(2, 0));
    let mut horde = Horde::default();
    horde.add(Enemy::at(start.offset(3, 0), 1));
    let mut flock = Flock::default();
    flock.add(Critter::at(start.offset(2, 1), 2));
    let stood = trader.position();
    for _ in 0..600 {
        horde.update_around(&map, &mut player, &mut flock, Some(&trader), (1.0, 0.0), FRAME);
        let at = player.position();
        assert!(apart(at, stood) >= PLAYER_RADIUS + TRADER_RADIUS - 0.05, "{at:?}");
        for enemy in horde.enemies() {
            let gap = apart(enemy.position(), stood);
            assert!(gap >= 2.0 * TRADER_RADIUS - 0.1, "enemy {gap}");
        }
        assert!(player.fits(&map));
    }
    assert_eq!(trader.position(), stood);
}
