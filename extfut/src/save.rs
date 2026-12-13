//! Saving a run to a file, and taking it up again.
//!
//! A save is everything about the world as it stands, written as JSON. Each run
//! has a file of its own; saving writes over it, so there is no going back to
//! an earlier point. Files go in one folder, named `run-N.json`.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::critter::Flock;
use crate::enemy::Horde;
use crate::ground::Ground;
use crate::hoard::Hoards;
use crate::map::Map;
use crate::player::Player;
use crate::quest::Quest;
use crate::trade::Visits;

/// Which layout of save this is. Saves of another are not read.
pub const SAVE_VERSION: u32 = 1;

/// What the name of a save file begins and ends with.
const PREFIX: &str = "run-";
const EXTENSION: &str = "json";

/// A run, as it stood when saved.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveGame {
    pub version: u32,
    /// Seconds since 1970 when it was saved.
    pub saved_at: u64,
    /// What the map was made from, which the rest of the world goes by too.
    pub seed: i64,
    /// How many levels down the player is, from 0 at the top.
    #[serde(default)]
    pub depth: u32,
    pub map: Map,
    pub player: Player,
    pub horde: Horde,
    pub flock: Flock,
    pub ground: Ground,
    pub hoards: Hoards,
    pub visits: Visits,
    /// The other levels the player has been on, as they were left, by depth.
    #[serde(default)]
    pub others: BTreeMap<u32, Level>,
    /// The errand of the level the player is on.
    #[serde(default)]
    pub quest: Option<Quest>,
}

/// A level the player is not on: everything there but them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Level {
    pub map: Map,
    pub horde: Horde,
    pub flock: Flock,
    pub ground: Ground,
    pub hoards: Hoards,
    pub visits: Visits,
    #[serde(default)]
    pub quest: Option<Quest>,
}

impl SaveGame {
    /// The world as given, saved now.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        seed: i64,
        map: Map,
        player: Player,
        horde: Horde,
        flock: Flock,
        ground: Ground,
        hoards: Hoards,
        visits: Visits,
    ) -> Self {
        Self {
            version: SAVE_VERSION,
            saved_at: now(),
            seed,
            depth: 0,
            map,
            player,
            horde,
            flock,
            ground,
            hoards,
            visits,
            others: BTreeMap::new(),
            quest: None,
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a save is always writable")
    }

    /// Reads a save, if it is one of this version.
    pub fn from_json(text: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Version {
            version: u32,
        }
        let version = serde_json::from_str::<Version>(text).map_err(|e| e.to_string())?.version;
        if version != SAVE_VERSION {
            return Err(format!("made by another version ({version}, not {SAVE_VERSION})"));
        }
        serde_json::from_str(text).map_err(|e| e.to_string())
    }

    /// A line telling this save from others, as of `now` (seconds since 1970).
    pub fn summary(&self, now: u64) -> String {
        format!(
            "Depth {}, level {}, {} coins, saved {}",
            self.depth + 1,
            self.player.level(),
            self.player.coins(),
            ago(now.saturating_sub(self.saved_at)),
        )
    }
}

/// Seconds since 1970.
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// How long `seconds` is, roughly, as in "5 minutes ago".
pub fn ago(seconds: u64) -> String {
    let (count, unit) = match seconds {
        0..60 => return "just now".to_string(),
        60..3_600 => (seconds / 60, "minute"),
        3_600..86_400 => (seconds / 3_600, "hour"),
        _ => (seconds / 86_400, "day"),
    };
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{plural} ago")
}

/// Writes `save` to `path`, all or nothing: a save cut short leaves the old
/// one as it was.
pub fn write(path: &Path, save: &SaveGame) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let partial = path.with_extension("partial");
    fs::write(&partial, save.to_json())?;
    fs::rename(&partial, path)
}

pub fn read(path: &Path) -> Result<SaveGame, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    SaveGame::from_json(&text)
}

/// The save files in `dir`, the most recently saved first.
pub fn list(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<(SystemTime, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| run_number(path).is_some())
        .map(|path| {
            let modified = fs::metadata(&path).and_then(|m| m.modified());
            (modified.unwrap_or(UNIX_EPOCH), path)
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    found.into_iter().map(|(_, path)| path).collect()
}

/// A path in `dir` for a new run, one not yet in use.
pub fn fresh_path(dir: &Path) -> PathBuf {
    let taken: Vec<u32> = list(dir).iter().filter_map(|path| run_number(path)).collect();
    let number = (1..).find(|n| !taken.contains(n)).unwrap_or(1);
    dir.join(format!("{PREFIX}{number}.{EXTENSION}"))
}

/// The N of `run-N.json`, if that is what the file is.
fn run_number(path: &Path) -> Option<u32> {
    if path.extension()? != EXTENSION {
        return None;
    }
    path.file_stem()?.to_str()?.strip_prefix(PREFIX)?.parse().ok()
}
