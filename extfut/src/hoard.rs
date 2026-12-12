//! Hidden treasure: caches buried in the ground, which only digging brings up.
//!
//! Nothing shows where one lies, short of a treasure map (see
//! [TREASURE_MAP](crate::item::TREASURE_MAP)): reading it marks the spot. The
//! ground gives up what is in it a bout of digging at a time, like rubble, and
//! what comes up is coins for the purse and items to pick up.
//!
//! Like the map, this is plain Rust with no Godot types.

use std::collections::BTreeSet;

use crate::item::{
    BRASS_BUTTON, GOLD_RING, IRON_HELM, ItemKind, PICKAXE, RUBY, SILVER_GOBLET, SPEAR,
};
use crate::map::{Map, TilePos};
use crate::player::Player;
use crate::rng::Rng;

/// Most hoards one request can bury.
pub const MAX_HOARDS: u32 = 20;
/// Effort, in the same measure as clearing rubble, a hoard takes to get out.
pub const HOARD_EFFORT: u32 = 6;
/// The least and most coins in a hoard.
pub const HOARD_COINS: (u32, u32) = (15, 60);
/// The fewest and most kinds of item in a hoard.
pub const HOARD_KINDS: (i32, i32) = (1, 3);
/// Hoards lie at least this many tiles from each other and from the way in,
/// each way, so that one map is of use for one hoard.
pub const HOARDS_APART: i32 = 6;

/// What a hoard may hold, and the most of each.
const TROVE: [(&ItemKind, i32); 7] = [
    (&SILVER_GOBLET, 1),
    (&GOLD_RING, 3),
    (&RUBY, 2),
    (&IRON_HELM, 1),
    (&PICKAXE, 1),
    (&SPEAR, 1),
    (&BRASS_BUTTON, 12),
];

/// What a bout of digging at a spot came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unearthing {
    /// Nothing is buried there. It will not be dug again.
    Barren,
    /// Something is, and this much effort more will get it out.
    Digging { left: u32 },
    /// It came up: see [Hoards::take_spoils].
    Found,
}

/// What a hoard held.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Spoils {
    /// Where it lay.
    pub at: TilePos,
    pub coins: u32,
    pub items: Vec<(&'static ItemKind, u32)>,
    /// Whether the player had been shown the place before digging it up.
    #[serde(default)]
    pub marked: bool,
}

/// One buried cache.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Hoard {
    pos: TilePos,
    /// Effort still to go before it is out.
    left: u32,
    coins: u32,
    items: Vec<(&'static ItemKind, u32)>,
    /// Whether the player has been shown where it is.
    marked: bool,
}

impl Hoard {
    pub const fn pos(&self) -> TilePos {
        self.pos
    }

    pub const fn is_marked(&self) -> bool {
        self.marked
    }

    /// Effort still to go.
    pub const fn left(&self) -> u32 {
        self.left
    }
}

/// All that is buried on a map, and where has been dug already.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Hoards {
    hoards: Vec<Hoard>,
    /// Places dug, with nothing to show for it, or with a hoard taken.
    searched: BTreeSet<TilePos>,
    /// What came up and has not been taken yet.
    spoils: Vec<Spoils>,
}

impl Hoards {
    /// Buries up to `count` hoards on dry floor that can be walked to, apart
    /// from each other and from the way in.
    pub fn bury(map: &Map, seed: u64, count: u32) -> Self {
        let way_in = Player::spawn(map).tile();
        let reachable = map.reachable();
        let mut floor: Vec<TilePos> = map
            .tiles()
            .map(|(pos, _)| pos)
            .filter(|pos| {
                reachable.contains(pos)
                    && map.is_passable(*pos)
                    && map.cover(*pos).is_none()
                    && map.rubble(*pos).is_none()
                    && !map.has_prop(*pos)
                    && map.stair_at(*pos).is_none()
            })
            .collect();
        // The map's own order says nothing, and a seed must keep its places.
        floor.sort();
        let far = |a: TilePos, b: TilePos| a.x.abs_diff(b.x).max(a.y.abs_diff(b.y)) as i32 >= HOARDS_APART;
        let mut rng = Rng::new(seed);
        let mut hoards: Vec<Hoard> = Vec::new();
        let count = count.min(MAX_HOARDS) as usize;
        for _ in 0..count * 20 {
            if hoards.len() == count || floor.is_empty() {
                break;
            }
            let pos = floor[rng.range(0, floor.len() as i32 - 1) as usize];
            if !far(pos, way_in) || hoards.iter().any(|other| !far(pos, other.pos)) {
                continue;
            }
            hoards.push(Hoard {
                pos,
                left: HOARD_EFFORT,
                coins: rng.range(HOARD_COINS.0 as i32, HOARD_COINS.1 as i32) as u32,
                items: trove(&mut rng),
                marked: false,
            });
        }
        Self { hoards, searched: BTreeSet::new(), spoils: Vec::new() }
    }

    /// Every hoard still in the ground.
    pub fn hoards(&self) -> &[Hoard] {
        &self.hoards
    }

    /// Where the player has been shown a hoard lies, and it is still there.
    pub fn marks(&self) -> impl Iterator<Item = TilePos> {
        self.hoards.iter().filter(|hoard| hoard.marked).map(|hoard| hoard.pos)
    }

    /// Where there has been digging for nothing, or a hoard has come up.
    pub fn searched(&self) -> impl Iterator<Item = TilePos> {
        self.searched.iter().copied()
    }

    pub fn is_searched(&self, pos: TilePos) -> bool {
        self.searched.contains(&pos)
    }

    /// How many hoards the player has not been shown the place of.
    pub fn unmarked(&self) -> usize {
        self.hoards.iter().filter(|hoard| !hoard.marked).count()
    }

    /// Shows the player where the nearest hoard they have not been shown lies,
    /// as seen from `from`. `None` if they have been shown them all.
    pub fn reveal_nearest(&mut self, from: (f32, f32)) -> Option<TilePos> {
        let near = |pos: TilePos| (pos.x as f32 - from.0).hypot(pos.y as f32 - from.1);
        let hoard = self
            .hoards
            .iter_mut()
            .filter(|hoard| !hoard.marked)
            .min_by(|a, b| near(a.pos).total_cmp(&near(b.pos)).then(a.pos.cmp(&b.pos)))?;
        hoard.marked = true;
        Some(hoard.pos)
    }

    /// Shows the player every one of them. Returns how many were not known.
    pub fn reveal_all(&mut self) -> usize {
        let unknown = self.unmarked();
        self.hoards.iter_mut().for_each(|hoard| hoard.marked = true);
        unknown
    }

    /// A bout of digging at `pos`, of `effort`. Digging where it has been dug
    /// to no avail is of no more use, and costs nothing here: see
    /// [Hoards::is_searched].
    pub fn dig(&mut self, pos: TilePos, effort: u32) -> Unearthing {
        let Some(at) = self.hoards.iter().position(|hoard| hoard.pos == pos) else {
            self.searched.insert(pos);
            return Unearthing::Barren;
        };
        let hoard = &mut self.hoards[at];
        hoard.left = hoard.left.saturating_sub(effort);
        if hoard.left > 0 {
            return Unearthing::Digging { left: hoard.left };
        }
        let hoard = self.hoards.remove(at);
        self.searched.insert(pos);
        self.spoils.push(Spoils {
            at: pos,
            coins: hoard.coins,
            items: hoard.items,
            marked: hoard.marked,
        });
        Unearthing::Found
    }

    /// What has come up since last asked, oldest first.
    pub fn take_spoils(&mut self) -> Vec<Spoils> {
        std::mem::take(&mut self.spoils)
    }
}

/// A few kinds of item out of the trove.
pub(crate) fn trove(rng: &mut Rng) -> Vec<(&'static ItemKind, u32)> {
    let mut items: Vec<(&'static ItemKind, u32)> = Vec::new();
    let kinds = rng.range(HOARD_KINDS.0, HOARD_KINDS.1);
    for _ in 0..kinds {
        let (kind, most) = TROVE[rng.range(0, TROVE.len() as i32 - 1) as usize];
        if items.iter().any(|(there, _)| *there == kind) {
            continue;
        }
        let number = (rng.range(1, most) as u32).min(kind.stack_limit());
        items.push((kind, number));
    }
    items
}

/// How far, in whole tiles, and in which direction (north being up the map) a
/// place is from a point.
pub fn direction_to(from: (f32, f32), to: TilePos) -> (u32, &'static str) {
    let (dx, dy) = (to.x as f32 - from.0, to.y as f32 - from.1);
    let distance = dx.hypot(dy).round() as u32;
    // Eight directions, counted from east round through south, as the map's
    // own y grows downwards.
    const NAMES: [&str; 8] =
        ["east", "south-east", "south", "south-west", "west", "north-west", "north", "north-east"];
    let turn = dy.atan2(dx).rem_euclid(std::f32::consts::TAU);
    let sector = ((turn / std::f32::consts::FRAC_PI_4).round() as usize) % 8;
    (distance, NAMES[sector])
}
