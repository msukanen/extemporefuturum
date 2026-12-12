//! Travelling traders: what they carry, how trading with them goes, and their
//! comings and goings.
//!
//! Neither their packs nor their purses are bottomless. What the player sells
//! to a trader can be bought back from that one, for as long as they are about.
//!
//! Like the map, this is plain Rust with no Godot types.

use crate::body::{BODY_RADIUS, Body};
use crate::combat::clear_between;
use crate::inventory::Inventory;
use crate::item::{
    FISHING_ROD, RAW_FISH,
    BRASS_BUTTON, CRACKED_CAULDRON, DRIED_MEAT, IRON_HELM, IRON_SCRAP, ItemKind, LEATHER_CAP,
    LEATHER_JERKIN, LEATHER_STRAP, PICKAXE, PLANK, RAW_MEAT, RUSTY_KNIFE, SCRAP_BREASTPLATE,
    SHOVEL, SPEAR, SPOON, TREASURE_MAP, WOODEN_CLUB, WORN_BOOTS,
};
use crate::map::{Cover, Map, Tile, TilePos};
use crate::player::Player;
use crate::rng::Rng;

/// Radius of a trader's body.
pub const TRADER_RADIUS: f32 = BODY_RADIUS;
/// How close, middle to middle, the player must be to trade.
pub const TRADE_REACH: f32 = 1.7;
/// A trader asks this many times what they pay for the same thing.
pub const MARKUP: u32 = 2;
/// Grams a trader's pack holds.
pub const TRADER_CARRY: u32 = 40_000;
/// The least and most money a visiting trader has on them.
pub const PURSE: (u32, u32) = (20, 80);
/// Seconds until the first visit, between these.
pub const FIRST_VISIT: (u32, u32) = (15, 30);
/// Seconds a visit lasts, between these, not counting time spent trading.
pub const STAY: (u32, u32) = (60, 90);
/// Seconds from one visit to the next, between these.
pub const AWAY: (u32, u32) = (45, 90);
/// A trader lets it be known this many seconds before leaving.
pub const LEAVING_SOON: f32 = 10.0;
/// A visiting trader turns up at least this far from the player, in tiles.
pub const ARRIVAL_DISTANCE: f32 = 4.0;
/// And at least this far from every enemy.
pub const ENEMY_BERTH: f32 = 6.0;

/// Seconds before trying again when there was nowhere to turn up.
const TRY_AGAIN: f32 = 5.0;
/// Nobody turns up closer to anybody than this, middle to middle.
const ELBOW_ROOM: f32 = 1.0;

/// What a trader may have along: the chance of it out of 100, and the least and
/// most of it.
const OFFERS: [(&ItemKind, u32, i32, i32); 21] = [
    (&FISHING_ROD, 20, 1, 1),
    (&RAW_FISH, 15, 1, 4),
    (&SHOVEL, 15, 1, 1),
    (&PICKAXE, 10, 1, 1),
    (&RUSTY_KNIFE, 20, 1, 1),
    (&WOODEN_CLUB, 15, 1, 1),
    (&SPEAR, 10, 1, 1),
    (&LEATHER_CAP, 20, 1, 1),
    (&IRON_HELM, 8, 1, 1),
    (&LEATHER_JERKIN, 15, 1, 1),
    (&SCRAP_BREASTPLATE, 6, 1, 1),
    (&WORN_BOOTS, 15, 1, 1),
    (&DRIED_MEAT, 55, 1, 6),
    (&RAW_MEAT, 20, 1, 4),
    (&SPOON, 30, 1, 4),
    (&BRASS_BUTTON, 30, 2, 10),
    (&LEATHER_STRAP, 40, 1, 5),
    (&PLANK, 25, 1, 3),
    (&IRON_SCRAP, 25, 1, 3),
    (&CRACKED_CAULDRON, 10, 1, 1),
    (&TREASURE_MAP, 25, 1, 2),
];

/// Planks a trader always has where there is a chasm to bridge, on top of
/// whatever else they have.
pub const PLANKS_FOR_CHASM: u32 = 10;

/// What a trader pays for one of a kind; nothing for what is of no interest.
pub const fn price_paid(kind: &ItemKind) -> u32 {
    kind.value()
}

/// What a trader asks for one of a kind.
pub const fn price_asked(kind: &ItemKind) -> u32 {
    kind.value().saturating_mul(MARKUP)
}

/// Items changing hands for money.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Deal {
    pub kind: &'static ItemKind,
    pub count: u32,
    /// What was paid for all of them.
    pub coins: u32,
}

/// Why nothing changed hands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoDeal {
    /// There is no such stack, or none of it was asked for.
    Nothing,
    /// The dead do no business.
    Dead,
    /// Not close enough, or with something solid in between.
    TooFar,
    /// Of no interest to anyone.
    Worthless,
    /// The trader has not the money for even one.
    TraderShort,
    /// The trader has no room for even one.
    TraderLoaded,
    /// The player has not the money for even one.
    PlayerShort,
    /// Even one is more than the player can carry.
    PlayerLoaded,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Trader {
    pub(crate) body: Body,
    stock: Inventory,
    /// What the player has sold to them, kept apart from the rest.
    sold: Inventory,
    coins: u32,
}

impl Trader {
    /// A trader in the middle of `pos` with empty pack and purse.
    pub const fn at(pos: TilePos) -> Self {
        Self {
            body: Body::at(pos),
            stock: Inventory::new(),
            sold: Inventory::new(),
            coins: 0,
        }
    }

    /// A trader in the middle of `pos` with whatever luck has given them to sell,
    /// which may be nothing, and some money. Where there is a `chasm` to cross
    /// they bring planks for it besides.
    pub fn stocked(pos: TilePos, rng: &mut Rng, chasm: bool) -> Self {
        let mut trader = Self::at(pos);
        for (kind, chance, least, most) in OFFERS {
            if rng.chance(chance) {
                trader.add_stock(kind, rng.range(least, most) as u32);
            }
        }
        if chasm {
            trader.add_stock(&PLANK, PLANKS_FOR_CHASM);
        }
        trader.coins = rng.range(PURSE.0 as i32, PURSE.1 as i32) as u32;
        trader
    }

    /// What they have for sale of their own.
    pub const fn stock(&self) -> &Inventory {
        &self.stock
    }

    /// What the player has sold to them, to be had back for what they paid.
    pub const fn sold(&self) -> &Inventory {
        &self.sold
    }

    /// What their pack weighs, with all of that in it.
    pub fn grams(&self) -> u32 {
        self.stock.grams().saturating_add(self.sold.grams())
    }

    /// Puts up to `count` items of their own in their pack, as far as it has
    /// room, and returns how many went in.
    pub fn add_stock(&mut self, kind: &'static ItemKind, count: u32) -> u32 {
        let room = self.room();
        self.stock.add(kind, count, room)
    }

    /// Grams their pack still has room for.
    fn room(&self) -> u32 {
        TRADER_CARRY.saturating_sub(self.grams())
    }

    /// The money they have.
    pub const fn coins(&self) -> u32 {
        self.coins
    }

    pub fn set_coins(&mut self, coins: u32) {
        self.coins = coins;
    }

    /// The middle of the body.
    pub const fn position(&self) -> (f32, f32) {
        (self.body.x, self.body.y)
    }

    /// The tile under the middle of the body.
    pub fn tile(&self) -> TilePos {
        self.body.tile()
    }

    /// Whether the player is close enough to trade, with nothing solid between.
    pub fn in_reach(&self, map: &Map, player: &Player) -> bool {
        let (to, from) = (self.position(), player.position());
        (to.0 - from.0).hypot(to.1 - from.1) <= TRADE_REACH && clear_between(map, from, to)
    }

    /// Has the player sell up to `count` items from their stack number `index`:
    /// as many of those as the trader can pay for and carry. They end up among
    /// what has been [sold](Trader::sold).
    pub fn player_sells(
        &mut self,
        map: &Map,
        player: &mut Player,
        index: usize,
        count: u32,
    ) -> Result<Deal, NoDeal> {
        self.open_to(map, player)?;
        let stack = *player.inventory().stacks().get(index).ok_or(NoDeal::Nothing)?;
        let kind = stack.kind();
        let count = count.min(stack.count());
        if count == 0 {
            return Err(NoDeal::Nothing);
        }
        let price = price_paid(kind);
        if price == 0 {
            return Err(NoDeal::Worthless);
        }
        let count = count.min(self.coins / price);
        if count == 0 {
            return Err(NoDeal::TraderShort);
        }
        let count = count.min(self.room() / kind.grams());
        if count == 0 {
            return Err(NoDeal::TraderLoaded);
        }
        player.remove_items(index, count).ok_or(NoDeal::Nothing)?;
        let room = self.room();
        self.sold.add(kind, count, room);
        let coins = price * count;
        self.coins -= coins;
        player.earn(coins);
        Ok(Deal { kind, count, coins })
    }

    /// Has the player buy up to `count` items from the trader's stack number
    /// `index`: as many of those as the player can pay for and carry.
    pub fn player_buys(
        &mut self,
        map: &Map,
        player: &mut Player,
        index: usize,
        count: u32,
    ) -> Result<Deal, NoDeal> {
        self.open_to(map, player)?;
        hand_over(&mut self.stock, &mut self.coins, price_asked, player, index, count)
    }

    /// Has the player buy back up to `count` items from stack number `index` of
    /// what they have [sold](Trader::sold), for what they got for them: as many
    /// as they can pay for and carry.
    pub fn player_buys_back(
        &mut self,
        map: &Map,
        player: &mut Player,
        index: usize,
        count: u32,
    ) -> Result<Deal, NoDeal> {
        self.open_to(map, player)?;
        hand_over(&mut self.sold, &mut self.coins, price_paid, player, index, count)
    }

    fn open_to(&self, map: &Map, player: &Player) -> Result<(), NoDeal> {
        if !player.is_alive() {
            Err(NoDeal::Dead)
        } else if !self.in_reach(map, player) {
            Err(NoDeal::TooFar)
        } else {
            Ok(())
        }
    }
}

/// Sells the player up to `count` items from stack number `index` of `wares`,
/// each for what `price` says, the money going into `purse`.
fn hand_over(
    wares: &mut Inventory,
    purse: &mut u32,
    price: fn(&ItemKind) -> u32,
    player: &mut Player,
    index: usize,
    count: u32,
) -> Result<Deal, NoDeal> {
    let stack = *wares.stacks().get(index).ok_or(NoDeal::Nothing)?;
    let kind = stack.kind();
    let count = count.min(stack.count());
    if count == 0 {
        return Err(NoDeal::Nothing);
    }
    let price = price(kind);
    if price == 0 {
        return Err(NoDeal::Worthless);
    }
    let count = count.min(player.coins() / price);
    if count == 0 {
        return Err(NoDeal::PlayerShort);
    }
    let count = player.pick_up(kind, count);
    if count == 0 {
        return Err(NoDeal::PlayerLoaded);
    }
    wares.remove(index, count);
    let coins = price * count;
    // Never more than they have, going by the count above.
    player.pay(coins);
    *purse = purse.saturating_add(coins);
    Ok(Deal { kind, count, coins })
}

/// News of a trader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum News {
    Arrived,
    /// About to go, in [LEAVING_SOON] seconds or less.
    LeavingSoon,
    Left,
}

/// The visits traders pay to a map: one now and then, for a while.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Visits {
    trader: Option<Trader>,
    rng: Rng,
    /// Seconds until the trader leaves, or with none about, until one arrives.
    left: f32,
    /// Whether it has been told that the trader is about to go.
    warned: bool,
}

impl Visits {
    /// Nobody there yet; the first visit is some way off.
    pub fn new(seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let left = seconds_between(&mut rng, FIRST_VISIT);
        Self { trader: None, rng, left, warned: false }
    }

    /// The trader visiting now, if any.
    pub const fn trader(&self) -> Option<&Trader> {
        self.trader.as_ref()
    }

    pub const fn trader_mut(&mut self) -> Option<&mut Trader> {
        self.trader.as_mut()
    }

    /// Seconds until the visiting trader leaves.
    pub fn leaves_in(&self) -> Option<f32> {
        self.trader.as_ref().map(|_| self.left)
    }

    /// Lets `seconds` pass. A trader arrives where the player can walk to,
    /// keeping clear of them and the `enemies`, and stays on while `trading`. One whose spot gets buried or
    /// flooded leaves at once.
    pub fn update(
        &mut self,
        map: &Map,
        player: &Player,
        enemies: &[(f32, f32)],
        trading: bool,
        seconds: f32,
    ) -> Option<News> {
        if !seconds.is_finite() || seconds <= 0.0 {
            return None;
        }
        let Some(trader) = self.trader.as_ref() else {
            self.left -= seconds;
            if self.left > 0.0 {
                return None;
            }
            let from_player = player.position();
            let near = map.walkable_from(player.tile());
            let spots: Vec<TilePos> = spots(map)
                .filter(|&pos| {
                    near.contains(&pos)
                        && map.stair_at(pos).is_none()
                        && away(pos, from_player) >= ARRIVAL_DISTANCE
                        && enemies.iter().all(|&enemy| away(pos, enemy) >= ENEMY_BERTH)
                })
                .collect();
            if spots.is_empty() {
                self.left = TRY_AGAIN;
                return None;
            }
            let pos = spots[self.rng.range(0, spots.len() as i32 - 1) as usize];
            let trader = Trader::stocked(pos, &mut self.rng, map.has_chasm());
            self.arrive(trader);
            return Some(News::Arrived);
        };
        let spot = trader.tile();
        let driven_off =
            !trader.body.fits(map) || map.cover(spot).is_some_and(Cover::is_water);
        if !driven_off && !trading {
            self.left -= seconds;
        }
        if driven_off || self.left <= 0.0 {
            self.dismiss();
            Some(News::Left)
        } else if self.left <= LEAVING_SOON && !self.warned {
            self.warned = true;
            Some(News::LeavingSoon)
        } else {
            None
        }
    }

    /// Has `trader` begin a visit where they stand, in place of any other.
    pub fn arrive(&mut self, trader: Trader) {
        self.trader = Some(trader);
        self.left = seconds_between(&mut self.rng, STAY);
        self.warned = false;
    }

    /// Brings a trader to the nearest good spot by the player, whether the one
    /// already visiting or a new one, and has the visit begin over. False if
    /// there is nowhere for one to stand.
    pub fn summon(&mut self, map: &Map, player: &Player, enemies: &[(f32, f32)]) -> bool {
        let from = player.position();
        let near = map.walkable_from(player.tile());
        let nearest = spots(map)
            .filter(|&pos| {
                near.contains(&pos)
                    && away(pos, from) >= ELBOW_ROOM
                    && enemies.iter().all(|&enemy| away(pos, enemy) >= ELBOW_ROOM)
            })
            .min_by(|&a, &b| {
                // In plain view first.
                let rank = |pos: TilePos| {
                    let hidden = !clear_between(map, from, (pos.x as f32, pos.y as f32));
                    (hidden, away(pos, from))
                };
                let (a, b) = (rank(a), rank(b));
                a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
            });
        let Some(pos) = nearest else {
            return false;
        };
        let trader = match self.trader.take() {
            Some(trader) => Trader { body: Body::at(pos), ..trader },
            None => Trader::stocked(pos, &mut self.rng, map.has_chasm()),
        };
        self.arrive(trader);
        true
    }

    /// Sends the visiting trader away. False if there was none.
    pub fn dismiss(&mut self) -> bool {
        let gone = self.trader.take().is_some();
        if gone {
            self.left = seconds_between(&mut self.rng, AWAY);
        }
        gone
    }
}

/// Where a trader may stand: dry floor of a location with open floor all around,
/// so as to be in nobody's way.
fn spots(map: &Map) -> impl Iterator<Item = TilePos> {
    map.tiles()
        .filter(|&(pos, tile)| {
            tile == Tile::Room
                && map.cover(pos).is_none()
                && (-1..=1).all(|dy| (-1..=1).all(|dx| map.is_passable(pos.offset(dx, dy))))
        })
        .map(|(pos, _)| pos)
}

fn away(pos: TilePos, from: (f32, f32)) -> f32 {
    (pos.x as f32 - from.0).hypot(pos.y as f32 - from.1)
}

fn seconds_between(rng: &mut Rng, (least, most): (u32, u32)) -> f32 {
    rng.range(least as i32, most as i32) as f32
}
