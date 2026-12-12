//! Props: large things standing on location floors, in the way.
//!
//! All of them stand taller than the player. They never cut anything off, nor
//! stop something as wide as the corridors from getting to every location that
//! it could get to before.

use super::{Map, Reach, Tile, TilePos, neighbourhood};
use crate::rng::Rng;

/// Most props a single request can place.
pub const MAX_PROPS: u32 = 128;

/// Tries per requested prop before giving up on finding a spot.
const ATTEMPTS: u32 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PropKind {
    Pillar,
    Statue,
    Boulder,
    Shelf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Prop {
    pub kind: PropKind,
    /// The tile of the footprint with the smallest coordinates.
    pub corner: TilePos,
    /// Size of the footprint along `x`.
    pub width: i32,
    /// Size of the footprint along `y`.
    pub depth: i32,
}

impl Prop {
    /// The tiles it stands on.
    pub fn tiles(&self) -> impl Iterator<Item = TilePos> + use<> {
        let Self { corner, width, depth, .. } = *self;
        (0..depth).flat_map(move |dy| (0..width).map(move |dx| corner.offset(dx, dy)))
    }

    fn random(rng: &mut Rng, corner: TilePos) -> Self {
        let (kind, width, depth) = match rng.range(0, 99) {
            0..35 => (PropKind::Pillar, 1, 1),
            35..55 => (PropKind::Statue, 1, 1),
            55..75 => (PropKind::Boulder, 2, 2),
            _ if rng.chance(50) => (PropKind::Shelf, 3, 1),
            _ => (PropKind::Shelf, 1, 3),
        };
        Self { kind, corner, width, depth }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PropParams {
    /// Props to place, at most [MAX_PROPS]. Fewer appear if there is no room.
    pub count: u32,
}

/// Places up to `params.count` props on the map and returns how many fit.
pub(super) fn furnish(map: &mut Map, seed: u64, params: &PropParams) -> u32 {
    let mut rng = Rng::new(seed);
    let floor: Vec<TilePos> = map
        .tiles
        .iter()
        .filter(|&(_, &tile)| tile == Tile::Room)
        .map(|(&pos, _)| pos)
        .collect();
    let anchors: Vec<TilePos> = map.locations.iter().map(|location| location.anchor()).collect();
    let mut reach = Reach::of(map);
    let mut placed = 0;
    'props: while placed < params.count.min(MAX_PROPS) && !floor.is_empty() {
        for _ in 0..ATTEMPTS {
            let corner = floor[rng.range(0, floor.len() as i32 - 1) as usize];
            let prop = Prop::random(&mut rng, corner);
            let fits = prop.tiles().all(|pos| {
                map.tiles.get(&pos) == Some(&Tile::Room)
                    && !map.is_water(pos)
                    && !map.is_chasm(pos)
                    && !map.rubble.contains_key(&pos)
                    && !map.threats.iter().any(|threat| threat.tiles().contains(&pos))
                    // Room around where corridors lead.
                    && !anchors.iter().any(|&anchor| neighbourhood(anchor, 1).any(|p| p == pos))
                    && neighbourhood(pos, 1).all(|near| map.stair_at(near).is_none())
                    // A free tile between one prop and the next.
                    && neighbourhood(pos, 1).all(|near| !map.prop_tiles.contains(&near))
            });
            if !fits {
                continue;
            }
            let tiles: Vec<TilePos> = prop.tiles().collect();
            map.prop_tiles.extend(&tiles);
            if reach.survives(map, &tiles) {
                map.props.push(prop);
                placed += 1;
                continue 'props;
            }
            for pos in &tiles {
                map.prop_tiles.remove(pos);
            }
        }
        break;
    }
    placed
}
