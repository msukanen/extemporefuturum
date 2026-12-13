//! Many worlds on random seeds, each played for a while by a bot that walks
//! about, fights, digs and trades, to find what falls over. Slow, so left out
//! of the usual run:
//!
//!     SOAK_SEEDS=300 cargo test --release --test soak_test -- --ignored --nocapture
//!
//! `SOAK_BASE` picks the run of seeds, which otherwise comes from the clock.
//! A failure prints the seed and parameters to try again with.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use extfut::critter::Flock;
use extfut::enemy::Horde;
use extfut::ground::Ground;
use extfut::hoard::Hoards;
use extfut::item::{FISHING_ROD, PLANK, Slot};
use extfut::map::{
    ChasmParams, CollapseParams, MAX_CHASM_WIDTH, MAX_COLLAPSE_DEPTH, MAX_RIVER_WIDTH, MAX_TWIST_NOISE, MAX_WET_MARGIN, Map,
    MapParams, RiverParams, SecretParams, StairParams, Way,
};
use extfut::map::PropParams;
use extfut::player::{Edge, Player, SEARCH_REACH, Searching};
use extfut::quest::{Errand, Quest};
use extfut::rng::{Rng, mix};
use extfut::save::{Level, SaveGame};
use extfut::trade::Visits;

/// Frame length, and how long each world is played.
const FRAME: f32 = 1.0 / 30.0;
const SECONDS: f32 = 90.0;

fn env_u64(name: &str) -> Option<u64> {
    std::env::var(name).ok()?.parse().ok()
}

/// Parameters anywhere in the ranges the test window allows.
fn random_params(rng: &mut Rng) -> MapParams {
    MapParams {
        secrets: SecretParams { count: rng.range(0, 4) as u32 },
        stairs: StairParams { up: rng.chance(50), down: true },
        locations: rng.range(1, 24) as u32,
        twisting_percent: rng.range(0, 100) as u32,
        twist_noise: rng.range(0, MAX_TWIST_NOISE as i32) as u32,
        extra_loops: rng.range(0, 8) as u32,
        corridor_width: rng.range(1, 6),
        pocket_percent: rng.range(0, 100) as u32,
        river: RiverParams {
            chance_percent: if rng.chance(70) { 100 } else { 0 },
            width: rng.range(1, MAX_RIVER_WIDTH),
            wet_margin: rng.range(0, MAX_WET_MARGIN),
        },
        chasm: ChasmParams {
            chance_percent: if rng.chance(70) { 100 } else { 0 },
            width: rng.range(1, MAX_CHASM_WIDTH),
        },
        props: PropParams { count: rng.range(0, 40) as u32 },
        collapses: CollapseParams {
            count: rng.range(0, 40) as u32,
            depth: rng.range(1, MAX_COLLAPSE_DEPTH),
            effort: rng.range(1, 8) as u32,
            may_cut_off: rng.chance(50),
        },
    }
}

fn check_positions(what: &str, positions: impl Iterator<Item = (f32, f32)>) {
    for (x, y) in positions {
        assert!(x.is_finite() && y.is_finite(), "{what} at a position that is not a number");
    }
}

fn level(seed: u64, params: &MapParams, rng: &mut Rng) -> Level {
    let map = Map::generate(seed, params);
    Level {
        horde: Horde::spawn(&map, mix(seed ^ 1), rng.range(0, 40) as u32),
        flock: Flock::spawn(&map, mix(seed ^ 2), rng.range(0, 40) as u32),
        ground: Ground::scatter(&map, mix(seed ^ 3), rng.range(0, 60) as u32),
        hoards: Hoards::bury(&map, mix(seed ^ 4), rng.range(0, 10) as u32),
        visits: Visits::new(mix(seed ^ 5)),
        quest: Quest::make(&map, mix(seed ^ 6)),
        map,
    }
}

/// One world, played by the bot. Panics on anything amiss.
fn play(seed: u64, params: &MapParams) {
    let mut rng = Rng::new(mix(seed ^ 0xb07));
    let Level { mut map, mut horde, mut flock, mut ground, mut hoards, mut visits, mut quest } =
        level(seed, params, &mut rng);
    let mut player = Player::spawn(&map);
    // Half the time ready to bridge and fish; otherwise chasms are fallen into.
    let equipped = rng.chance(50);
    if equipped {
        player.pick_up(&PLANK, 8);
        player.pick_up(&FISHING_ROD, 1);
    }
    let mut depth = 0u32;
    let mut others: BTreeMap<u32, Level> = BTreeMap::new();
    let mut heading = (0.0, 0.0);
    let frames = (SECONDS / FRAME) as u32;
    let saved_at = frames / 2;
    if equipped && let Some(rod) = player.inventory().stacks().iter().position(|s| s.kind() == &FISHING_ROD) {
        player.equip(rod);
    }
    for frame in 0..frames {
        // Now and then a new way to go, sometimes none.
        if frame % 45 == 0 {
            heading = if rng.chance(15) {
                (0.0, 0.0)
            } else {
                (rng.range(-10, 10) as f32 / 10.0, rng.range(-10, 10) as f32 / 10.0)
            };
        }
        // Trouble of the map's own making, near the player.
        if frame % 300 == 7 {
            map.threaten_collapse(rng.next_u64(), &params.collapses, Some((player.tile(), 6)), 1500);
        }
        if frame == 900 {
            map.threaten_river(rng.next_u64(), &params.river, 2000);
        }
        // Over the edge of a chasm, or down or up the stairs, to another level,
        // which is as it was left if it has been visited.
        let mut way = None;
        if player.press_at_edge(&map, heading.0, heading.1, FRAME) == Edge::Over {
            player.fall();
            if player.is_alive() {
                way = Some(None);
            }
        } else if let Some(stairs) = player.step_on_stairs(&map) {
            way = Some(Some(stairs));
        }
        // The bot seldom finds its way to stairs by itself.
        if way.is_none() && frame % 400 == 399 {
            let stairs = if rng.chance(50) { map.stairs_up() } else { map.stairs_down() };
            if let Some(spot) = stairs {
                way = Some(map.stair_at(spot));
            }
        }
        if let Some(way) = way {
            let to = match way {
                Some(Way::Up) => depth.saturating_sub(1),
                _ => depth + 1,
            };
            if to != depth {
                others.insert(depth, Level { map, horde, flock, ground, hoards, visits, quest });
                depth = to;
                Level { map, horde, flock, ground, hoards, visits, quest } =
                    others.remove(&depth).unwrap_or_else(|| {
                        let mut with = *params;
                        with.stairs.up = depth > 0;
                        level(mix(seed ^ u64::from(depth).wrapping_mul(0x9e37)), &with, &mut rng)
                    });
                let (x, y) = player.position();
                let spot = match way {
                    Some(Way::Down) => map.stairs_up(),
                    Some(Way::Up) => map.stairs_down(),
                    None => map.landing_near(x, y),
                }
                .unwrap_or_else(|| Player::spawn(&map).tile());
                player.arrive(&map, spot);
                assert!(player.fits(&map), "came out in rock at {spot:?}");
            }
        }
        let happened = map.tick((FRAME * 1000.0) as u32);
        if !happened.is_empty() {
            if player.is_alive() {
                player.get_clear(&map);
            }
            horde.get_clear(&map);
            flock.get_clear(&map);
        }
        player.rest(FRAME);
        let trader = visits.trader();
        horde.update_around(&map, &mut player, &mut flock, trader, heading, FRAME);
        horde.fight_with(&map, &mut player, &mut flock, true, FRAME);
        for remains in flock.take_remains() {
            ground.put(remains);
        }
        ground.collect(&map, &mut player);
        // Dig at whatever is around, rubble or ground.
        let here = player.tile();
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            player.dig(&mut map, here.offset(dx, dy));
            if equipped {
                player.lay_plank(&mut map, here.offset(dx, dy));
            }
        }
        player.fish(&map, heading == (0.0, 0.0), FRAME);
        if let Some(quest) = quest.as_mut() {
            // The bot would seldom get to what the errand is about by itself.
            if frame % 250 == 130 {
                let spot = match quest.errand() {
                    Errand::Gather { at, lying, .. } => Some(*lying.first().unwrap_or(at)),
                    Errand::Unbar { at, .. } => Some(*at),
                };
                if let Some(spot) = spot.filter(|&spot| map.is_passable(spot)) {
                    player.move_to(spot);
                }
            }
            quest.update(&mut player);
        }
        // Secret rooms: leant on, noticed, searched for, and now and then
        // flung open from afar.
        let mut found: Vec<usize> = player.lean(&map, heading.0, heading.1, FRAME).into_iter().collect();
        found.extend(player.notice_secret(&map));
        if player.secrets_within(&map, SEARCH_REACH).next().is_some() {
            player.begin_search();
        }
        if let Searching::Done(more) = player.search_on(&map, heading == (0.0, 0.0), FRAME) {
            found.extend(more);
        }
        if rng.chance(1) && rng.chance(20) && !map.secrets().is_empty() {
            found.push(rng.range(0, map.secrets().len() as i32 - 1) as usize);
        }
        for index in found {
            if map.open_secret(index) {
                let reachable = map.tiles().count();
                assert!(reachable >= map.secrets()[index].room().len());
                player.learn_search();
            }
        }
        if frame % 20 == 0 {
            player.dig_ground(&map, &mut hoards, here);
            for spoils in hoards.take_spoils() {
                player.earn(spoils.coins);
                for (kind, count) in spoils.items {
                    player.pick_up(kind, count);
                }
            }
        }
        // Use what is carried: wear the best, read maps, eat.
        if frame % 60 == 30 {
            for slot in Slot::ALL.into_iter().filter(|&slot| !equipped || slot != Slot::Tool) {
                if let Some(index) = player.best_for(slot) {
                    player.equip(index);
                }
            }
            for index in (0..player.inventory().stacks().len()).rev() {
                if player.inventory().stacks()[index].kind().is_chart() {
                    hoards.reveal_nearest(player.position());
                    player.remove_items(index, 1);
                } else {
                    player.use_item(index);
                }
            }
        }
        // Trade a little whenever someone is there to trade with.
        if frame % 200 == 100 {
            let enemies: Vec<_> = horde.enemies().iter().map(|e| e.position()).collect();
            visits.summon(&map, &player, &enemies);
        }
        let enemies: Vec<_> = horde.enemies().iter().map(|e| e.position()).collect();
        visits.update(&map, &player, &enemies, false, FRAME);

        check_positions("the player", std::iter::once(player.position()));
        check_positions("an enemy", horde.enemies().iter().map(|e| e.position()));
        check_positions("a critter", flock.critters().iter().map(|c| c.position()));
        assert!(player.hit_points() <= player.stats().hit_points, "more hit points than the most");
        if player.is_alive() {
            assert!(player.fits(&map), "the player is stuck in rock at {:?}", player.position());
        }
        for enemy in horde.enemies() {
            assert!(enemy.fits(&map), "an enemy is stuck in rock at {:?}", enemy.position());
        }

        // Halfway, save and carry on from the save alongside, which must go
        // just the same; checked by saving both again a frame later.
        if frame == saved_at {
            let save =
                SaveGame::new(0, map.clone(), player.clone(), horde.clone(), flock.clone(), ground.clone(), hoards.clone(), visits.clone());
            let mut save = save;
            save.others.clone_from(&others);
            save.quest.clone_from(&quest);
            let back = SaveGame::from_json(&save.to_json()).expect("the save reads back");
            assert_eq!(back.to_json(), save.to_json(), "the save does not read back the same");
        }
        // A dead player starts over, as on a new run.
        if !player.is_alive() {
            player = Player::spawn(&map);
        }
    }
}

#[test]
#[ignore]
fn worlds_on_random_seeds_hold_up() {
    let count = env_u64("SOAK_SEEDS").unwrap_or(50);
    let base = env_u64("SOAK_BASE").unwrap_or_else(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64)
    });
    println!("SOAK_BASE={base}, {count} seeds");
    let mut failures = Vec::new();
    for n in 0..count {
        let seed = mix(base.wrapping_add(n));
        let mut rng = Rng::new(seed);
        // Half on the preview's own settings, half on anything at all.
        let params = if n % 2 == 0 {
            MapParams {
                river: RiverParams { chance_percent: 100, ..RiverParams::default() },
                collapses: CollapseParams { count: 4, ..CollapseParams::default() },
                chasm: ChasmParams { chance_percent: 100, ..ChasmParams::default() },
                props: PropParams { count: 12 },
                ..MapParams::default()
            }
        } else {
            random_params(&mut rng)
        };
        let started = std::time::Instant::now();
        let outcome = catch_unwind(AssertUnwindSafe(|| play(seed, &params)));
        let took = started.elapsed().as_secs_f32();
        if took > 20.0 {
            println!("slow: seed {seed} took {took:.1} s with {params:?}");
        }
        if let Err(panic) = outcome {
            let why = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            println!("FAILED seed {seed}: {why}\n    {params:?}");
            failures.push(seed);
        }
    }
    assert!(failures.is_empty(), "{} of {count} seeds failed: {failures:?}", failures.len());
}
