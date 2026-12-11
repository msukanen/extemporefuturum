use extfut::critter::Flock;
use extfut::enemy::Horde;
use extfut::ground::Ground;
use extfut::hoard::Hoards;
use extfut::item::{FISHING_ROD, PLANK, RAW_FISH, RAW_MEAT};
use extfut::map::{ChasmParams, Cover, Map, MapParams, PLANKS_PER_TILE, RiverParams, TilePos};
use extfut::player::{Edge, FALL_DAMAGE_PERCENT, Fished, Laid, PLAYER_STATS, Player, TEETER_SECONDS};
use extfut::save::SaveGame;
use extfut::trade::{PLANKS_FOR_CHASM, Visits};

const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

fn with_chasm(seed: u64) -> Map {
    let params = MapParams {
        chasm: ChasmParams { chance_percent: 100, ..ChasmParams::default() },
        ..MapParams::default()
    };
    Map::generate(seed, &params)
}

fn chasm_tiles(map: &Map) -> Vec<TilePos> {
    map.covers().filter(|&(_, cover)| cover == Cover::Chasm).map(|(pos, _)| pos).collect()
}

/// A map with a chasm, a dry tile at its edge, the chasm tile beside it and
/// the way from one to the other.
fn at_the_edge() -> (Map, TilePos, TilePos, (i32, i32)) {
    for seed in 0..50 {
        let map = with_chasm(seed);
        for chasm in chasm_tiles(&map) {
            for (dx, dy) in SIDES {
                let stand = chasm.offset(-dx, -dy);
                let open_around = SIDES.iter().all(|&(sx, sy)| {
                    let near = stand.offset(sx, sy);
                    near == chasm || map.is_passable(near)
                });
                if map.is_passable(stand) && map.cover(stand).is_none() && open_around {
                    return (map, stand, chasm, (dx, dy));
                }
            }
        }
    }
    panic!("no map had a chasm with an edge to stand on");
}

#[test]
fn a_chasm_opens_only_on_floor_and_cuts_the_way_across() {
    let mut cut = 0;
    for seed in 0..30 {
        let map = with_chasm(seed);
        let tiles = chasm_tiles(&map);
        assert!(!tiles.is_empty(), "seed {seed} has no chasm");
        assert!(map.has_chasm());
        for &pos in &tiles {
            assert!(map.tile(pos).is_some(), "chasm off the floor at {pos:?}");
            assert!(!map.is_passable(pos));
            assert!(map.rubble(pos).is_none() && !map.has_prop(pos));
        }
        let way_in = Player::spawn(&map).tile();
        let walkable = map.walkable_from(way_in);
        let floor = map.tiles().filter(|&(pos, _)| map.is_passable(pos)).count();
        if walkable.len() < floor {
            cut += 1;
        }
    }
    assert!(cut >= 20, "only {cut} of 30 chasms cut the map");
}

#[test]
fn without_asking_there_is_no_chasm() {
    for seed in 0..10 {
        assert!(!Map::generate(seed, &MapParams::default()).has_chasm());
    }
}

#[test]
fn nothing_starts_out_in_a_chasm() {
    for seed in 0..20 {
        let map = with_chasm(seed);
        let in_chasm = |(x, y): (f32, f32)| map.is_chasm(TilePos::new(x.round() as i32, y.round() as i32));
        assert!(!in_chasm(Player::spawn(&map).position()));
        assert!(!Horde::spawn(&map, seed, 30).enemies().iter().any(|e| in_chasm(e.position())));
        assert!(!Flock::spawn(&map, seed, 30).critters().iter().any(|c| in_chasm(c.position())));
        assert!(!Ground::scatter(&map, seed, 60).piles().iter().any(|p| in_chasm(p.at)));
        assert!(!Hoards::bury(&map, seed, 10).hoards().iter().any(|h| map.is_chasm(h.pos())));
    }
}

#[test]
fn planks_laid_make_a_bridge_that_can_be_walked() {
    let (mut map, stand, chasm, _) = at_the_edge();
    let mut player = Player::at(stand);
    assert_eq!(player.lay_plank(&mut map, chasm), Laid::NoPlanks);
    assert_eq!(player.lay_plank(&mut map, stand), Laid::Nothing);
    player.pick_up(&PLANK, PLANKS_PER_TILE + 1);
    let before = map.walkable_from(stand).len();
    for laid in 1..=PLANKS_PER_TILE {
        player.rest(10.0);
        let outcome = player.lay_plank(&mut map, chasm);
        if laid < PLANKS_PER_TILE {
            assert_eq!(outcome, Laid::Plank { left: PLANKS_PER_TILE - laid });
            assert_eq!(map.planks_at(chasm), laid);
            assert!(map.is_chasm(chasm));
        } else {
            assert_eq!(outcome, Laid::Bridged);
        }
    }
    assert_eq!(map.cover(chasm), Some(Cover::Bridge));
    assert!(map.is_passable(chasm));
    assert!(map.walkable_from(stand).len() > before);
    // The one left over stays in the pack.
    assert_eq!(player.inventory().stacks()[0].count(), 1);
    player.rest(10.0);
    assert_eq!(player.lay_plank(&mut map, chasm), Laid::Nothing, "a bridge takes no more");
}

#[test]
fn planks_go_down_at_the_pace_of_work_and_within_reach() {
    let (mut map, stand, chasm, (dx, dy)) = at_the_edge();
    let mut player = Player::at(stand);
    player.pick_up(&PLANK, 4);
    assert!(matches!(player.lay_plank(&mut map, chasm), Laid::Plank { .. } | Laid::Bridged));
    assert_eq!(player.lay_plank(&mut map, chasm), Laid::Resting);
    player.rest(10.0);
    let far = chasm.offset(dx * 5, dy * 5);
    if map.is_chasm(far) {
        assert_eq!(player.lay_plank(&mut map, far), Laid::Far);
    }
}

#[test]
fn walking_at_the_edge_goes_over_it_and_away_does_not() {
    let (map, stand, _, (dx, dy)) = at_the_edge();
    let mut player = Player::at(stand);
    // Walk up to the edge first.
    for _ in 0..30 {
        if player.steps_into_chasm(&map, dx as f32, dy as f32) {
            break;
        }
        player.walk(&map, dx as f32, dy as f32, 0.02);
    }
    assert!(player.steps_into_chasm(&map, dx as f32, dy as f32));
    assert!(!player.steps_into_chasm(&map, -dx as f32, -dy as f32));
    assert!(!player.steps_into_chasm(&map, 0.0, 0.0));
    assert!(player.fits(&map), "the edge stops the body like a wall");
}

#[test]
fn a_fall_hurts_and_can_kill() {
    let mut player = Player::at(TilePos::new(0, 0));
    let damage = player.fall();
    assert_eq!(damage, (PLAYER_STATS.hit_points * FALL_DAMAGE_PERCENT).div_ceil(100));
    assert_eq!(player.hit_points(), PLAYER_STATS.hit_points - damage);
    while player.is_alive() {
        player.fall();
    }
    assert_eq!(player.fall(), 0, "the dead fall no further");
}

#[test]
fn a_landing_is_on_dry_floor_that_leads_somewhere() {
    for seed in 0..20 {
        let map = with_chasm(seed);
        for (x, y) in [(0.0, 0.0), (500.0, -500.0), (-37.5, 12.25)] {
            let spot = map.landing_near(x, y).expect("somewhere to land");
            assert!(map.is_passable(spot) && map.cover(spot).is_none());
            assert!(map.reachable().contains(&spot));
        }
    }
}

#[test]
fn traders_come_to_the_player_s_side_with_planks_for_the_chasm() {
    let mut visited = 0;
    for seed in 0..15 {
        let map = with_chasm(seed);
        let player = Player::spawn(&map);
        let near = map.walkable_from(player.tile());
        let mut visits = Visits::new(seed);
        let mut arrived = false;
        for _ in 0..2_000 {
            visits.update(&map, &player, &[], false, 0.5);
            if let Some(trader) = visits.trader() {
                assert!(near.contains(&trader.tile()), "seed {seed}: trader across the chasm");
                let planks = trader.stock().stacks().iter().filter(|s| s.kind() == &PLANK);
                assert!(planks.map(|s| s.count()).sum::<u32>() >= PLANKS_FOR_CHASM);
                arrived = true;
                visited += 1;
                break;
            }
        }
        // A small side may have nowhere for a trader to stand.
        if !arrived {
            continue;
        }
        let mut summoned = Visits::new(seed);
        if summoned.summon(&map, &player, &[]) {
            assert!(near.contains(&summoned.trader().unwrap().tile()));
        }
    }
    assert!(visited >= 10, "traders came on only {visited} of 15 maps");
}

/// A map with deep water, and a dry tile beside it.
fn by_deep_water() -> (Map, TilePos) {
    for seed in 0..50 {
        let params = MapParams {
            river: RiverParams { chance_percent: 100, width: 6, ..RiverParams::default() },
            ..MapParams::default()
        };
        let map = Map::generate(seed, &params);
        let deep: Vec<TilePos> =
            map.covers().filter(|&(_, c)| c == Cover::Deep).map(|(pos, _)| pos).collect();
        for pos in deep {
            for (dx, dy) in SIDES {
                let stand = pos.offset(dx, dy);
                if map.is_passable(stand) && map.cover(stand) != Some(Cover::Deep) && map.tile(stand).is_some() {
                    return (map, stand);
                }
            }
        }
    }
    panic!("no map had deep water to fish in");
}

#[test]
fn standing_still_by_deep_water_with_a_rod_catches_fish() {
    let (map, stand) = by_deep_water();
    let mut player = Player::at(stand);
    assert_eq!(player.fish(&map, true, 1.0), Fished::Not, "no rod");
    player.pick_up(&FISHING_ROD, 1);
    player.equip(0);
    let mut caught = 0;
    let mut waited = false;
    for _ in 0..600 {
        match player.fish(&map, true, 0.1) {
            Fished::Caught { kind, kept } => {
                assert_eq!(kind, &RAW_FISH);
                assert!(kept);
                caught += 1;
            }
            Fished::Waiting(percent) => {
                assert!(percent < 100);
                waited = true;
            }
            Fished::Not => panic!("not fishing by deep water"),
        }
    }
    assert!(waited && caught >= 5, "{caught} caught in a minute");
    let fish = player.inventory().stacks().iter().find(|s| s.kind() == &RAW_FISH).unwrap();
    assert_eq!(fish.count(), caught);
}

#[test]
fn moving_or_dry_land_catches_nothing() {
    let (map, stand) = by_deep_water();
    let mut player = Player::at(stand);
    player.pick_up(&FISHING_ROD, 1);
    player.equip(0);
    for _ in 0..600 {
        assert_eq!(player.fish(&map, false, 0.1), Fished::Not);
    }
    // Half a wait, then a step: the wait starts over.
    for _ in 0..30 {
        player.fish(&map, true, 0.1);
    }
    player.fish(&map, false, 0.1);
    assert!(matches!(player.fish(&map, true, 0.1), Fished::Waiting(p) if p < 5));
    let dry = Map::generate(3, &MapParams::default());
    let mut landlubber = Player::spawn(&dry);
    landlubber.pick_up(&FISHING_ROD, 1);
    landlubber.equip(0);
    assert_eq!(landlubber.fish(&dry, true, 100.0), Fished::Not);
}

#[test]
fn fish_is_food_worth_more_than_meat() {
    assert!(RAW_FISH.heals() > 0);
    assert!(RAW_FISH.value() > RAW_MEAT.value());
    assert!(RAW_FISH.stacks());
}

#[test]
fn bridges_half_built_and_depth_are_saved() {
    let (mut map, stand, chasm, _) = at_the_edge();
    let mut player = Player::at(stand);
    player.pick_up(&PLANK, 1);
    player.lay_plank(&mut map, chasm);
    let mut save = SaveGame::new(
        5,
        map,
        player,
        Horde::default(),
        Flock::default(),
        Ground::default(),
        Hoards::default(),
        Visits::new(1),
    );
    save.depth = 3;
    let back = SaveGame::from_json(&save.to_json()).unwrap();
    assert_eq!(back.depth, 3);
    assert_eq!(back.map.planks_at(chasm), 1);
    assert_eq!(back.map, save.map);
    // Saves from before depths and chasms read as the top level.
    let old = save.to_json().replace("\"depth\":3,", "");
    assert_eq!(SaveGame::from_json(&old).unwrap().depth, 0);
}

#[test]
fn even_a_wide_chasm_on_a_small_map_leaves_somewhere_to_stand() {
    for seed in 0..400 {
        let params = MapParams {
            locations: 1 + (seed % 3) as u32,
            chasm: ChasmParams { chance_percent: 100, width: extfut::map::MAX_CHASM_WIDTH },
            ..MapParams::default()
        };
        let map = Map::generate(seed, &params);
        let floor = map.tiles().count();
        let gap = chasm_tiles(&map).len();
        assert!(gap * 100 <= floor * 40, "seed {seed}: {gap} of {floor} tiles taken");
        assert!(!map.is_chasm(map.entrance()), "seed {seed}: the way in is gone");
        let spawn = Player::spawn(&map);
        assert!(spawn.fits(&map), "seed {seed}: nowhere to start");
        let landing = map.landing_near(0.0, 0.0).expect("somewhere to land");
        let mut landed = spawn.clone();
        landed.move_to(landing);
        assert!(landed.fits(&map), "seed {seed}: landed in rock at {landing:?}");
    }
}

/// A player walked right up to the chasm's edge, and the way into it.
fn at_the_brink() -> (Map, Player, (f32, f32)) {
    let (map, stand, _, (dx, dy)) = at_the_edge();
    let mut player = Player::at(stand);
    let way = (dx as f32, dy as f32);
    for _ in 0..30 {
        if player.steps_into_chasm(&map, way.0, way.1) {
            break;
        }
        player.walk(&map, way.0, way.1, 0.02);
    }
    assert!(player.steps_into_chasm(&map, way.0, way.1));
    (map, player, way)
}

#[test]
fn pushing_at_the_edge_teeters_before_going_over() {
    let (map, mut player, (dx, dy)) = at_the_brink();
    let frame = TEETER_SECONDS / 10.0;
    let mut frames = 0;
    let over = loop {
        frames += 1;
        match player.press_at_edge(&map, dx, dy, frame) {
            Edge::Teetering { left } => assert!(left > 0.0 && left <= TEETER_SECONDS),
            Edge::Over => break frames,
            Edge::Safe => panic!("walking into the chasm is not safe"),
        }
        assert!(frames < 100);
    };
    assert!((9..=11).contains(&over), "went over after {over} frames, not about 10");
}

#[test]
fn stepping_back_in_time_steadies_the_player() {
    let (map, mut player, (dx, dy)) = at_the_brink();
    let most = TEETER_SECONDS * 0.8;
    // Most of the way to going over, then a step back, then most of it again.
    for _ in 0..3 {
        assert!(matches!(player.press_at_edge(&map, dx, dy, most), Edge::Teetering { .. }));
        assert_eq!(player.press_at_edge(&map, -dx, -dy, 0.01), Edge::Safe);
    }
    // Standing still counts as stepping back.
    assert!(matches!(player.press_at_edge(&map, dx, dy, most), Edge::Teetering { .. }));
    assert_eq!(player.press_at_edge(&map, 0.0, 0.0, 0.01), Edge::Safe);
    assert!(matches!(player.press_at_edge(&map, dx, dy, most), Edge::Teetering { .. }));
    assert_eq!(player.press_at_edge(&map, dx, dy, most), Edge::Over);
}
