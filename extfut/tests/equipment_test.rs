mod common;

use extfut::combat::{Stats, Target};
use extfut::enemy::{ENEMY_RADIUS, Enemy, Horde};
use extfut::equipment::BARE_HANDS;
use extfut::item::{
    CRACKED_CAULDRON, Fitting, IRON_HELM, ItemKind, LEATHER_CAP, LEATHER_JERKIN, PICKAXE,
    RUSTY_KNIFE, SCRAP_BREASTPLATE, SHOVEL, SPEAR, SPOON, Slot, WOODEN_CLUB, WORN_BOOTS,
};
use extfut::map::{CollapseParams, Dig, Map, MapParams, TilePos};
use extfut::player::{Dug, PLAYER_RADIUS, PLAYER_STATS, Player, Used};

use common::FRAME;

const GEAR: [&ItemKind; 10] = [
    &RUSTY_KNIFE,
    &WOODEN_CLUB,
    &SPEAR,
    &SHOVEL,
    &PICKAXE,
    &LEATHER_CAP,
    &IRON_HELM,
    &LEATHER_JERKIN,
    &SCRAP_BREASTPLATE,
    &WORN_BOOTS,
];

/// A player at a spot with an open stretch eastwards, carrying all they can.
fn open_stretch() -> (Map, TilePos) {
    (0..300)
        .find_map(|seed| {
            let map = Map::generate(seed, &MapParams::default());
            let start = map.tiles().map(|(pos, _)| pos).find(|&pos| {
                (-1..=3).all(|dx| (-1..=1).all(|dy| map.is_passable(pos.offset(dx, dy))))
            })?;
            Some((map, start))
        })
        .expect("no open stretch")
}

/// A map with rubble, and a player standing next to some of it.
fn by_rubble(effort: u32) -> (Map, Player, TilePos) {
    let params = MapParams {
        collapses: CollapseParams { count: 6, effort, ..CollapseParams::default() },
        ..MapParams::default()
    };
    (0..300)
        .find_map(|seed| {
            let map = Map::generate(seed, &params);
            map.rubble_tiles().find_map(|(rubble, _)| {
                let beside = [(0, 1), (1, 0), (0, -1), (-1, 0)]
                    .map(|(dx, dy)| rubble.offset(dx, dy))
                    .into_iter()
                    .find(|&pos| map.is_passable(pos))?;
                let player = Player::at(beside);
                player.can_reach(rubble).then_some((map.clone(), player, rubble))
            })
        })
        .expect("no rubble to stand beside")
}

fn bag(player: &mut Player, kind: &'static ItemKind) -> usize {
    assert_eq!(player.pick_up(kind, 1), 1, "{}", kind.name());
    player.inventory().stacks().iter().position(|stack| stack.kind() == kind).unwrap()
}

#[test]
fn gear_is_described_by_what_it_does() {
    for kind in GEAR {
        let fitting = kind.fitting().unwrap_or_else(|| panic!("{}", kind.name()));
        assert!(!fitting.describe().is_empty());
        assert!(!kind.stacks(), "{} would stack", kind.name());
    }
    assert_eq!(SHOVEL.fitting().map(|f| f.slot()), Some(Slot::Tool));
    assert_eq!(SPEAR.fitting().map(|f| f.slot()), Some(Slot::Weapon));
    assert_eq!(IRON_HELM.fitting().map(|f| f.slot()), Some(Slot::Head));
    assert_eq!(SCRAP_BREASTPLATE.fitting().map(|f| f.slot()), Some(Slot::Body));
    assert_eq!(WORN_BOOTS.fitting().map(|f| f.slot()), Some(Slot::Feet));
    assert_eq!(SPOON.fitting(), None);
    assert!(matches!(PICKAXE.fitting(), Some(Fitting::Digger { .. })));
}

#[test]
fn equipping_moves_it_from_the_pack_to_its_place() {
    let mut player = Player::at(TilePos::new(0, 0));
    let spear = bag(&mut player, &SPEAR);
    assert!(player.equipment().is_empty());
    assert_eq!(player.use_item(spear), Some(Used::Equipped { kind: &SPEAR, replaced: None }));
    assert_eq!(player.equipment().worn(Slot::Weapon), Some(&SPEAR));
    assert_eq!(player.inventory().count(&SPEAR), 0);
    assert!(player.inventory().is_empty());
}

#[test]
fn what_cannot_be_equipped_is_left_alone() {
    let mut player = Player::at(TilePos::new(0, 0));
    let spoon = bag(&mut player, &SPOON);
    let pot = bag(&mut player, &CRACKED_CAULDRON);
    assert_eq!(player.equip(spoon), None);
    assert_eq!(player.equip(pot), None);
    assert_eq!(player.equip(99), None);
    assert!(player.equipment().is_empty());
    assert_eq!(player.inventory().stacks().len(), 2);
}

#[test]
fn a_new_one_takes_the_place_of_the_old_and_sends_it_back() {
    let mut player = Player::at(TilePos::new(0, 0));
    let club = bag(&mut player, &WOODEN_CLUB);
    player.equip(club);
    let knife = bag(&mut player, &RUSTY_KNIFE);
    assert_eq!(
        player.equip(knife),
        Some(Used::Equipped { kind: &RUSTY_KNIFE, replaced: Some(&WOODEN_CLUB) })
    );
    assert_eq!(player.equipment().worn(Slot::Weapon), Some(&RUSTY_KNIFE));
    assert_eq!(player.inventory().count(&WOODEN_CLUB), 1);
    assert_eq!(player.inventory().count(&RUSTY_KNIFE), 0);
}

#[test]
fn each_place_holds_its_own() {
    let mut player = Player::at(TilePos::new(0, 0));
    for kind in [&SPEAR, &SHOVEL, &IRON_HELM, &SCRAP_BREASTPLATE, &WORN_BOOTS] {
        let index = bag(&mut player, kind);
        assert!(matches!(player.equip(index), Some(Used::Equipped { replaced: None, .. })));
    }
    for (slot, kind) in
        Slot::ALL.into_iter().zip([&SPEAR, &SHOVEL, &IRON_HELM, &SCRAP_BREASTPLATE, &WORN_BOOTS])
    {
        assert_eq!(player.equipment().worn(slot), Some(kind));
    }
    assert_eq!(player.equipment().items().count(), 5);
}

#[test]
fn taking_it_off_puts_it_back_in_the_pack() {
    let mut player = Player::at(TilePos::new(0, 0));
    let cap = bag(&mut player, &LEATHER_CAP);
    player.equip(cap);
    assert_eq!(player.unequip(Slot::Feet), None);
    assert_eq!(player.unequip(Slot::Head), Some(&LEATHER_CAP));
    assert!(player.equipment().is_empty());
    assert_eq!(player.inventory().count(&LEATHER_CAP), 1);
    assert_eq!(player.unequip(Slot::Head), None);
    assert_eq!(player.equipment().gear().protection, 0);
}

#[test]
fn equipment_counts_towards_the_load() {
    let mut player = Player::at(TilePos::new(0, 0));
    let plate = bag(&mut player, &SCRAP_BREASTPLATE);
    let before = player.load();
    player.equip(plate);
    assert_eq!(player.load(), before);
    assert_eq!(player.inventory().grams(), 0);
    assert_eq!(player.equipment().grams(), SCRAP_BREASTPLATE.grams());
    // It takes room that pick-ups would otherwise have.
    let room = player.capacity() - player.load();
    let pots = room / CRACKED_CAULDRON.grams();
    assert_eq!(player.pick_up(&CRACKED_CAULDRON, pots + 5), pots);
    // Taking things off and swapping never needs room, even when full.
    assert!(player.unequip(Slot::Body).is_some());
    let again = player.inventory().stacks().iter().position(|s| s.kind() == &SCRAP_BREASTPLATE);
    assert!(player.equip(again.unwrap()).is_some());
    assert!(player.load() <= player.capacity());
}

#[test]
fn the_dead_equip_nothing() {
    let mut player = Player::at(TilePos::new(0, 0));
    let cap = bag(&mut player, &LEATHER_CAP);
    player.equip(cap);
    let helm = bag(&mut player, &IRON_HELM);
    player.hurt(u32::MAX);
    assert_eq!(player.equip(helm), None);
    assert_eq!(player.use_item(helm), None);
    assert_eq!(player.unequip(Slot::Head), None);
    assert_eq!(player.equipment().worn(Slot::Head), Some(&LEATHER_CAP));
}

#[test]
fn a_weapon_changes_attack_speed_and_reach_but_not_hit_points() {
    let mut player = Player::at(TilePos::new(0, 0));
    let bare = player.stats();
    assert_eq!(bare, PLAYER_STATS);
    for (kind, attack, speed, reach) in
        [(&RUSTY_KNIFE, 2, 1.3, 0.05), (&WOODEN_CLUB, 4, 0.9, 0.15), (&SPEAR, 5, 0.8, 0.45)]
    {
        let index = bag(&mut player, kind);
        player.equip(index);
        let stats = player.stats();
        assert_eq!(stats.hit_points, bare.hit_points);
        assert_eq!(stats.attack, bare.attack + attack);
        assert!((stats.attack_speed - bare.attack_speed * speed).abs() < 1e-5);
        assert!((stats.melee_range - (bare.melee_range + reach)).abs() < 1e-5);
    }
    player.unequip(Slot::Weapon);
    assert_eq!(player.stats(), bare);
}

#[test]
fn levels_and_new_stats_keep_what_is_wielded() {
    let mut player = Player::at(TilePos::new(0, 0));
    let spear = bag(&mut player, &SPEAR);
    player.equip(spear);
    let levels = player.gain_experience(1_000);
    assert!(levels > 0);
    assert_eq!(player.stats().attack, PLAYER_STATS.attack + levels + 5);
    let tougher = Stats { attack: 20, ..PLAYER_STATS };
    player.set_stats(tougher);
    assert_eq!(player.stats().attack, 25);
    assert_eq!(player.equipment().worn(Slot::Weapon), Some(&SPEAR));
}

#[test]
fn a_wielded_weapon_hits_harder_and_further() {
    let (map, start) = open_stretch();
    let target = Stats { hit_points: 1_000, attack: 0, attack_speed: 0.0, melee_range: 0.0 };
    // Bare-handed they fall a little short of a tile away; a spear makes it.
    let short = 1.0 - PLAYER_RADIUS - ENEMY_RADIUS - 0.2;
    let struck = |wielding: Option<&'static ItemKind>, apart: i32| {
        let mut player = Player::at(start);
        player.set_stats(Stats { melee_range: short, ..PLAYER_STATS });
        if let Some(kind) = wielding {
            let index = bag(&mut player, kind);
            player.equip(index);
        }
        let mut horde = Horde::default();
        horde.add(Enemy::at(start.offset(apart, 0), 1).with_stats(target));
        let blows = horde.fight(&map, &mut player, true, FRAME);
        blows.first().map(|blow| blow.damage)
    };
    assert_eq!(struck(None, 1), None);
    assert_eq!(struck(Some(&SPEAR), 1), Some(PLAYER_STATS.attack + 5));
    assert_eq!(struck(None, 0), Some(PLAYER_STATS.attack));
    assert_eq!(struck(Some(&RUSTY_KNIFE), 0), Some(PLAYER_STATS.attack + 2));
}

#[test]
fn armor_takes_a_share_off_each_blow() {
    let mut player = Player::at(TilePos::new(0, 0));
    assert_eq!(player.stats().hit_points, 100);
    for (kind, protection) in [(&LEATHER_CAP, 5), (&LEATHER_JERKIN, 15), (&WORN_BOOTS, 20)] {
        let index = bag(&mut player, kind);
        player.equip(index);
        assert_eq!(player.equipment().gear().protection, protection, "{}", kind.name());
    }
    // 20 percent off 10 is 8.
    player.hurt(10);
    assert_eq!(player.hit_points(), 92);
    // Rounded against the wearer, and never to nothing.
    player.hurt(1);
    assert_eq!(player.hit_points(), 91);
    player.hurt(0);
    assert_eq!(player.hit_points(), 91);
}

#[test]
fn armor_is_per_place_and_the_total_is_capped() {
    let mut player = Player::at(TilePos::new(0, 0));
    // A better helm in place of a cap does not add to it.
    for kind in [&LEATHER_CAP, &IRON_HELM] {
        let index = bag(&mut player, kind);
        player.equip(index);
    }
    assert_eq!(player.equipment().gear().protection, 12);
    for kind in [&SCRAP_BREASTPLATE, &WORN_BOOTS] {
        let index = bag(&mut player, kind);
        player.equip(index);
    }
    assert_eq!(player.equipment().gear().protection, 12 + 25 + 5);
    player.unequip(Slot::Body);
    assert_eq!(player.equipment().gear().protection, 12 + 5);
}

#[test]
fn blows_reported_are_what_got_through() {
    let (map, start) = open_stretch();
    let hitter = Stats { hit_points: 100, attack: 20, attack_speed: 1.0, melee_range: 0.5 };
    let taken = |armored: bool| {
        let mut player = Player::at(start);
        player.set_stats(Stats { attack: 0, ..PLAYER_STATS });
        if armored {
            for kind in [&IRON_HELM, &SCRAP_BREASTPLATE] {
                let index = bag(&mut player, kind);
                player.equip(index);
            }
        }
        let mut horde = Horde::default();
        horde.add(Enemy::at(start.offset(1, 0), 1).with_stats(hitter));
        let blows = horde.fight(&map, &mut player, false, FRAME);
        let blow = blows.first().expect("a blow");
        assert_eq!(blow.target, Target::Player);
        (blow.damage, 100 - player.hit_points())
    };
    assert_eq!(taken(false), (20, 20));
    // 37 percent off 20 leaves 12.6, which counts as 13.
    assert_eq!(taken(true), (13, 13));
}

#[test]
fn enemies_take_blows_whole_whatever_the_player_wears() {
    // Whatever the player wears, enemies take blows whole.
    let (map, start) = open_stretch();
    let mut player = Player::at(start);
    let plate = bag(&mut player, &SCRAP_BREASTPLATE);
    player.equip(plate);
    let target = Stats { hit_points: 1_000, attack: 0, attack_speed: 0.0, melee_range: 0.0 };
    let mut horde = Horde::default();
    horde.add(Enemy::at(start.offset(1, 0), 1).with_stats(target));
    let blow = horde.fight(&map, &mut player, true, FRAME)[0];
    assert_eq!(blow.damage, PLAYER_STATS.attack);
    assert_eq!(horde.enemies()[0].hit_points(), 1_000 - PLAYER_STATS.attack);
}

#[test]
fn what_is_dug_with_goes_by_the_tool() {
    let mut player = Player::at(TilePos::new(0, 0));
    assert_eq!(player.digger(), BARE_HANDS);
    for (kind, effort, interval) in [(&SHOVEL, 2, 0.6), (&PICKAXE, 3, 0.9)] {
        let index = bag(&mut player, kind);
        player.equip(index);
        assert_eq!(player.digger().effort, effort);
        assert!((player.digger().interval - interval).abs() < 1e-5);
    }
    // The pickaxe took the shovel's place.
    assert_eq!(player.inventory().count(&SHOVEL), 1);
    player.unequip(Slot::Tool);
    assert_eq!(player.digger(), BARE_HANDS);
}

#[test]
fn a_bout_of_digging_takes_off_the_effort_of_the_tool() {
    let (mut map, mut player, rubble) = by_rubble(6);
    let before = map.rubble(rubble).unwrap();
    assert_eq!(player.dig(&mut map, rubble), Dug::Bout(Dig::Remaining(before - 1)));
    player.rest(10.0);
    let shovel = bag(&mut player, &SHOVEL);
    player.equip(shovel);
    assert_eq!(player.dig(&mut map, rubble), Dug::Bout(Dig::Remaining(before - 3)));
    player.rest(10.0);
    let pick = bag(&mut player, &PICKAXE);
    player.equip(pick);
    assert_eq!(player.dig(&mut map, rubble), Dug::Bout(Dig::Cleared));
    assert_eq!(map.rubble(rubble), None);
}

#[test]
fn digging_waits_between_bouts() {
    let (mut map, mut player, rubble) = by_rubble(6);
    let interval = BARE_HANDS.interval;
    assert!(matches!(player.dig(&mut map, rubble), Dug::Bout(_)));
    let left = map.rubble(rubble);
    // However often they try, nothing comes of it until rested.
    for _ in 0..10 {
        assert_eq!(player.dig(&mut map, rubble), Dug::Resting);
    }
    assert_eq!(map.rubble(rubble), left);
    player.rest(interval * 0.9);
    assert_eq!(player.dig(&mut map, rubble), Dug::Resting);
    player.rest(interval * 0.2);
    assert!(matches!(player.dig(&mut map, rubble), Dug::Bout(_)));
}

#[test]
fn holding_on_digs_at_the_pace_of_the_tool() {
    let tools = [(None, 1, 0.8_f32), (Some(&SHOVEL), 2, 0.6), (Some(&PICKAXE), 3, 0.9)];
    for (tool, effort, interval) in tools {
        // So much rubble that it does not run out.
        let (mut map, mut player, rubble) = by_rubble(1_000);
        if let Some(kind) = tool {
            let index = bag(&mut player, kind);
            player.equip(index);
        }
        let start = map.rubble(rubble).unwrap();
        let seconds = 10.0;
        let mut bouts = 0;
        for _ in 0..(seconds / FRAME) as u32 {
            player.rest(FRAME);
            if matches!(player.dig(&mut map, rubble), Dug::Bout(_)) {
                bouts += 1;
            }
        }
        // One at once, then one each time the tool is ready again.
        let expected = (seconds / interval) as u32;
        assert!((expected..=expected + 1).contains(&bouts), "{tool:?}: {bouts} of {expected}");
        assert_eq!(map.rubble(rubble), Some(start - bouts * effort), "{tool:?}");
    }
}

#[test]
fn digging_needs_rubble_reach_and_life() {
    let (mut map, mut player, rubble) = by_rubble(6);
    // Nowhere there is no rubble.
    let clear = map.tiles().map(|(pos, _)| pos).find(|&pos| map.rubble(pos).is_none()).unwrap();
    assert_eq!(player.dig(&mut map, clear), Dug::Nothing);
    assert!(player.can_dig(), "nothing dug, nothing spent");
    // Rubble beyond reach.
    let (x, y) = player.position();
    player.move_to(TilePos::new(x.round() as i32 + 40, y.round() as i32 + 40));
    assert!(!player.can_reach(rubble));
    assert_eq!(player.dig(&mut map, rubble), Dug::Far);
    assert!(player.can_dig(), "nothing dug, nothing spent");
    // The dead dig no more.
    let (mut map, mut player, rubble) = by_rubble(6);
    player.hurt(u32::MAX);
    let before = map.rubble(rubble);
    assert_eq!(player.dig(&mut map, rubble), Dug::Dead);
    assert_eq!(map.rubble(rubble), before);
}

#[test]
fn time_with_nothing_to_dig_is_not_saved_up() {
    let (mut map, mut player, rubble) = by_rubble(6);
    player.rest(100.0);
    assert!(matches!(player.dig(&mut map, rubble), Dug::Bout(_)));
    assert_eq!(player.dig(&mut map, rubble), Dug::Resting);
}

#[test]
fn items_fall_into_categories_with_their_own_pictures() {
    use extfut::item::{Category, DRIED_MEAT, IRON_SCRAP, ODD_PEBBLE, RAW_MEAT};
    for weapon in [&RUSTY_KNIFE, &WOODEN_CLUB, &SPEAR] {
        assert_eq!(weapon.category(), Category::Weapon);
    }
    for tool in [&SHOVEL, &PICKAXE] {
        assert_eq!(tool.category(), Category::Tool);
    }
    for armor in [&LEATHER_CAP, &IRON_HELM, &LEATHER_JERKIN, &SCRAP_BREASTPLATE, &WORN_BOOTS] {
        assert_eq!(armor.category(), Category::Armor);
    }
    for food in [&RAW_MEAT, &DRIED_MEAT] {
        assert_eq!(food.category(), Category::Food);
    }
    for other in [&SPOON, &IRON_SCRAP, &ODD_PEBBLE, &CRACKED_CAULDRON] {
        assert_eq!(other.category(), Category::Other);
    }
    let icons = [Category::Weapon, Category::Tool, Category::Armor, Category::Food, Category::Other]
        .map(Category::icon);
    for (at, icon) in icons.iter().enumerate() {
        assert!(!icon.is_empty());
        assert!(!icons[..at].contains(icon), "two categories share {icon}");
    }
    assert!(SPEAR.label().starts_with(Category::Weapon.icon()));
    assert!(SPEAR.label().ends_with(SPEAR.name()));
    // Where each kind of equipment goes has the same picture as the thing.
    assert_eq!(Slot::Weapon.category(), Category::Weapon);
    assert_eq!(Slot::Head.category(), Category::Armor);
    assert_eq!(Slot::Tool.category(), Category::Tool);
}

#[test]
fn the_best_for_a_place_is_found_among_what_is_carried() {
    let mut player = Player::at(TilePos::new(0, 0));
    assert_eq!(player.best_for(Slot::Weapon), None);
    let knife = bag(&mut player, &RUSTY_KNIFE);
    bag(&mut player, &SPOON);
    assert_eq!(player.best_for(Slot::Weapon), Some(knife));
    assert_eq!(player.best_for(Slot::Head), None);
    bag(&mut player, &SPEAR);
    bag(&mut player, &WOODEN_CLUB);
    let best = player.best_for(Slot::Weapon).unwrap();
    assert_eq!(player.inventory().stacks()[best].kind().name(), "spear");
    bag(&mut player, &SHOVEL);
    bag(&mut player, &PICKAXE);
    let tool = player.best_for(Slot::Tool).unwrap();
    assert_eq!(player.inventory().stacks()[tool].kind().name(), "pickaxe");
    bag(&mut player, &LEATHER_CAP);
    bag(&mut player, &IRON_HELM);
    let head = player.best_for(Slot::Head).unwrap();
    assert_eq!(player.inventory().stacks()[head].kind().name(), "iron helm");
}

/// The number of the stack holding `kind`.
fn stack_of(player: &Player, kind: &ItemKind) -> usize {
    player.inventory().stacks().iter().position(|stack| std::ptr::eq(stack.kind(), kind)).unwrap()
}

#[test]
fn anything_to_wield_or_wear_beats_going_without() {
    let player = Player::at(TilePos::new(0, 0));
    for kind in [&RUSTY_KNIFE, &SPEAR, &LEATHER_CAP, &SCRAP_BREASTPLATE, &WORN_BOOTS] {
        assert!(player.is_upgrade(kind), "{} should beat nothing", kind.name());
    }
}

#[test]
fn a_digging_tool_must_beat_bare_hands_and_a_rod_does_not() {
    let player = Player::at(TilePos::new(0, 0));
    assert!(player.is_upgrade(&SHOVEL));
    assert!(player.is_upgrade(&PICKAXE));
    assert!(!player.is_upgrade(&extfut::item::FISHING_ROD), "a rod digs worse than hands");
}

#[test]
fn only_what_is_better_than_what_is_on_counts() {
    let mut player = Player::at(TilePos::new(0, 0));
    player.pick_up(&LEATHER_CAP, 1);
    player.pick_up(&IRON_HELM, 1);
    let cap = stack_of(&player, &LEATHER_CAP);
    assert!(player.use_item(cap).is_some());
    assert!(player.is_upgrade(&IRON_HELM), "better than the cap on the head");
    assert!(!player.is_upgrade(&LEATHER_CAP), "no better than itself");
    let helm = stack_of(&player, &IRON_HELM);
    assert!(player.use_item(helm).is_some());
    assert!(!player.is_upgrade(&IRON_HELM));
    assert!(!player.is_upgrade(&LEATHER_CAP), "worse than the helm now on");
    // A different place is a different matter.
    assert!(player.is_upgrade(&WORN_BOOTS));
}

#[test]
fn what_cannot_be_equipped_is_never_an_upgrade() {
    let player = Player::at(TilePos::new(0, 0));
    assert!(!player.is_upgrade(&SPOON));
    assert!(!player.is_upgrade(&CRACKED_CAULDRON));
}
