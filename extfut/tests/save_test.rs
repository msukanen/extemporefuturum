use std::fs;
use std::path::PathBuf;

use extfut::critter::Flock;
use extfut::enemy::Horde;
use extfut::ground::Ground;
use extfut::hoard::Hoards;
use extfut::item::{KINDS, SHOVEL, TREASURE_MAP, kind_named};
use extfut::map::{CollapseParams, Map, MapParams, RiverParams, TilePos};
use extfut::player::Player;
use extfut::quest::Quest;
use extfut::save::{self, Level, SAVE_VERSION, SaveGame, ago};
use extfut::trade::Visits;

/// A whole world with a bit of everything in it.
fn world(seed: u64) -> SaveGame {
    let params = MapParams {
        river: RiverParams { chance_percent: 100, ..RiverParams::default() },
        collapses: CollapseParams { count: 3, ..CollapseParams::default() },
        ..MapParams::default()
    };
    let map = Map::generate(seed, &params);
    let mut player = Player::spawn(&map);
    player.pick_up(&SHOVEL, 1);
    player.pick_up(&TREASURE_MAP, 2);
    player.equip(0);
    player.earn(17);
    let horde = Horde::spawn(&map, seed ^ 1, 6);
    let flock = Flock::spawn(&map, seed ^ 2, 4);
    let ground = Ground::scatter(&map, seed ^ 3, 8);
    let mut hoards = Hoards::bury(&map, seed ^ 4, 3);
    hoards.reveal_nearest(player.position());
    let visits = Visits::new(seed ^ 5);
    SaveGame::new(seed as i64, map, player, horde, flock, ground, hoards, visits)
}

/// Lets a few seconds go by for everyone in it.
fn play(save: &mut SaveGame) {
    for _ in 0..120 {
        save.map.tick(50);
        save.horde.update_with(&save.map, &mut save.player, &mut save.flock, (1.0, 0.3), 0.05);
    }
}

fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("extfut-save-test-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn every_item_kind_is_found_by_its_own_name() {
    for kind in KINDS {
        assert_eq!(kind_named(kind.name()), Some(kind));
    }
    let mut names: Vec<&str> = KINDS.iter().map(|kind| kind.name()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), KINDS.len(), "two kinds share a name");
    assert_eq!(kind_named("no such thing"), None);
}

#[test]
fn a_world_reads_back_as_it_was_written() {
    let mut save = world(7);
    play(&mut save);
    let text = save.to_json();
    let back = SaveGame::from_json(&text).expect("it reads back");
    assert_eq!(back.to_json(), text);
    assert_eq!(back.map, save.map);
    assert_eq!(back.player, save.player);
    assert_eq!(back.seed, 7);
}

#[test]
fn a_world_read_back_goes_on_as_it_would_have() {
    let mut save = world(11);
    play(&mut save);
    let mut back = SaveGame::from_json(&save.to_json()).unwrap();
    play(&mut save);
    play(&mut back);
    assert_eq!(back.to_json(), save.to_json());
}

#[test]
fn saves_of_another_version_or_mangled_are_not_read() {
    let text = world(3).to_json();
    let older = text.replacen(
        &format!("\"version\":{SAVE_VERSION}"),
        &format!("\"version\":{}", SAVE_VERSION + 1),
        1,
    );
    assert!(SaveGame::from_json(&older).unwrap_err().contains("version"));
    assert!(SaveGame::from_json(&text[..text.len() / 2]).is_err());
    let renamed = text.replace("\"shovel\"", "\"spade\"");
    assert!(SaveGame::from_json(&renamed).unwrap_err().contains("spade"));
}

#[test]
fn tile_positions_are_written_as_x_comma_y() {
    let json = serde_json::to_string(&TilePos::new(-3, 12)).unwrap();
    assert_eq!(json, "\"-3,12\"");
    assert_eq!(serde_json::from_str::<TilePos>(&json).unwrap(), TilePos::new(-3, 12));
    assert!(serde_json::from_str::<TilePos>("\"3\"").is_err());
}

#[test]
fn each_run_gets_its_own_file_and_saving_writes_over_it() {
    let dir = scratch_dir("files");
    assert!(save::list(&dir).is_empty());
    let first = save::fresh_path(&dir);
    assert!(first.ends_with("run-1.json"));
    save::write(&first, &world(1)).unwrap();
    let second = save::fresh_path(&dir);
    assert!(second.ends_with("run-2.json"));
    save::write(&second, &world(2)).unwrap();
    fs::write(dir.join("notes.txt"), "not a save").unwrap();
    assert_eq!(save::list(&dir).len(), 2);
    // Saving again goes to the same file.
    let mut changed = world(1);
    changed.player.earn(1_000);
    save::write(&first, &changed).unwrap();
    assert_eq!(save::list(&dir).len(), 2);
    assert_eq!(save::read(&first).unwrap().player.coins(), changed.player.coins());
    assert_eq!(save::list(&dir)[0], first, "the latest saved comes first");
    // A gap left by a deleted run is filled.
    fs::remove_file(&first).unwrap();
    assert!(save::fresh_path(&dir).ends_with("run-1.json"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn how_long_ago_reads_naturally() {
    assert_eq!(ago(5), "just now");
    assert_eq!(ago(60), "1 minute ago");
    assert_eq!(ago(7_200), "2 hours ago");
    assert_eq!(ago(86_400 * 3), "3 days ago");
}

#[test]
fn levels_left_behind_are_saved_with_the_run() {
    let mut save = world(13);
    let other = world(14);
    save.others.insert(
        3,
        Level {
            map: other.map.clone(),
            horde: other.horde,
            flock: other.flock,
            ground: other.ground,
            hoards: other.hoards,
            visits: other.visits,
            quest: Quest::make(&other.map, 14),
        },
    );
    let text = save.to_json();
    let back = SaveGame::from_json(&text).expect("it reads back");
    assert_eq!(back.to_json(), text);
    assert_eq!(back.others[&3].map, save.others[&3].map);
    assert_eq!(back.others[&3].quest, save.others[&3].quest);
}
