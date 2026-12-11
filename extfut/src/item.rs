//! Items, what they are made of, and what they weigh.

use std::num::NonZeroU32;

/// Most items that go in one stack, however light.
pub const MAX_STACK: u32 = 50;
/// A stack weighs no more than this many grams, which sets how many of a heavy
/// item fit in one.
pub const STACK_GRAMS: u32 = 5_000;

/// Something an item can be made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Material {
    Iron,
    Brass,
    Wood,
    Leather,
    Meat,
    Silver,
    Gold,
    Gem,
}

/// Where on the body, or in the hands, something is carried to be of use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slot {
    /// What is fought with.
    Weapon,
    /// What is dug with.
    Tool,
    Head,
    Body,
    Feet,
}

impl Slot {
    /// Every slot, in the order they are listed.
    pub const ALL: [Slot; 5] = [Self::Weapon, Self::Tool, Self::Head, Self::Body, Self::Feet];

    /// Where in [Slot::ALL] it comes.
    pub const fn index(self) -> usize {
        match self {
            Self::Weapon => 0,
            Self::Tool => 1,
            Self::Head => 2,
            Self::Body => 3,
            Self::Feet => 4,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Weapon => "Weapon",
            Self::Tool => "Tool",
            Self::Head => "Head",
            Self::Body => "Body",
            Self::Feet => "Feet",
        }
    }
}

/// What sort of thing an item is, for telling them apart at a glance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Weapon,
    Tool,
    Armor,
    Food,
    /// Shows where something is hidden.
    Map,
    /// Everything else: materials, trinkets and junk.
    Other,
}

impl Category {
    /// A picture that says it without words, for those who do not read the
    /// words. A symbol or emoji, so whatever draws it needs a font that has it.
    pub const fn icon(self) -> &'static str {
        match self {
            Self::Weapon => "\u{2694}",
            Self::Tool => "\u{26cf}",
            Self::Armor => "\u{1f6e1}",
            Self::Food => "\u{1f356}",
            Self::Map => "\u{1f5fa}",
            Self::Other => "\u{1f4e6}",
        }
    }
}

impl Slot {
    /// The kind of thing that goes there.
    pub const fn category(self) -> Category {
        match self {
            Self::Weapon => Category::Weapon,
            Self::Tool => Category::Tool,
            Self::Head | Self::Body | Self::Feet => Category::Armor,
        }
    }
}

/// What an item does for whoever has it equipped.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fitting {
    /// Adds to what a blow does, and to how far it lands. Quick weapons have a
    /// `speed` above 1 and slow ones below, which scales the wielder's own.
    Weapon { attack: u32, speed: f32, reach: f32 },
    /// Digs `effort` a bout, one bout every `interval` seconds.
    Digger { effort: u32, interval: f32 },
    /// Takes `protection` percent off the damage from blows.
    Armor { slot: Slot, protection: u32 },
    /// Catches a fish every `interval` seconds of standing still by deep water.
    Rod { interval: f32 },
}

// Nothing here is ever NaN, so equality is whole.
impl Eq for Fitting {}

impl Fitting {
    /// Where it is carried to be of use.
    pub const fn slot(&self) -> Slot {
        match *self {
            Self::Weapon { .. } => Slot::Weapon,
            Self::Digger { .. } => Slot::Tool,
            Self::Armor { slot, .. } => slot,
            Self::Rod { .. } => Slot::Tool,
        }
    }

    /// A rough measure of how good it is at its job, for picking the better of
    /// two that fit the same place. Only comparable within one [Slot].
    pub fn worth(&self) -> f32 {
        match *self {
            Self::Weapon { attack, speed, reach } => attack as f32 * speed + reach * 0.01,
            Self::Digger { effort, interval } => effort as f32 / interval.max(0.01) + effort as f32 * 0.01,
            Self::Armor { protection, .. } => protection as f32,
            // Not to be picked over something to dig with.
            Self::Rod { .. } => 0.0,
        }
    }

    /// What it does, in a few words.
    pub fn describe(&self) -> String {
        match *self {
            Self::Weapon { attack, speed, reach } => {
                format!("weapon: +{attack} attack, {speed}x speed, +{reach} range")
            }
            Self::Digger { effort, interval } => {
                format!("digs {effort} every {interval} s")
            }
            Self::Armor { slot, protection } => {
                format!("{}: stops {protection}%", slot.name().to_lowercase())
            }
            Self::Rod { interval } => format!("fishing: a catch every {interval} s"),
        }
    }
}

/// A quantity of one [Material].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaterialAmount {
    pub material: Material,
    pub grams: NonZeroU32,
}

impl MaterialAmount {
    /// `grams` of `material`.
    ///
    /// # Panics
    /// If `grams` is zero. In a `const` item that is a compile-time error.
    pub const fn new(material: Material, grams: u32) -> Self {
        Self {
            material,
            grams: NonZeroU32::new(grams).expect("material amount must not be zero"),
        }
    }
}

/// The fixed properties shared by every item of one kind. Two kinds with all the
/// same properties are one and the same.
///
/// Plain money is not an item kind in this sense: it has no composition.
#[derive(Debug, PartialEq, Eq)]
pub struct ItemKind {
    name: &'static str,
    value: u32,
    materials: &'static [MaterialAmount],
    /// Grams of it that are of no use as material.
    bulk: u32,
    stacks: bool,
    heals: u32,
    fitting: Option<Fitting>,
    /// Whether reading it shows where something lies buried.
    chart: bool,
}

impl ItemKind {
    /// A kind of item that does not stack, which is what things such as armor
    /// call for. It weighs what its materials do.
    pub const fn new(name: &'static str, value: u32, materials: &'static [MaterialAmount]) -> Self {
        Self {
            name,
            value,
            materials,
            bulk: 0,
            stacks: false,
            heals: 0,
            fitting: None,
            chart: false,
        }
    }

    /// The same kind of item, a map to something buried: reading it shows where
    /// (see [Hoards](crate::hoard::Hoards)), and uses it up.
    pub const fn chart(mut self) -> Self {
        self.chart = true;
        self
    }

    /// Whether reading it shows where something lies buried.
    pub const fn is_chart(&self) -> bool {
        self.chart
    }

    /// The same kind of item, several of which can share a stack.
    pub const fn stacking(mut self) -> Self {
        self.stacks = true;
        self
    }

    /// The same kind of item with `grams` of weight on top of its materials.
    pub const fn with_bulk(mut self, grams: u32) -> Self {
        self.bulk = grams;
        self
    }

    /// The same kind of item, edible and giving back `hit_points`.
    pub const fn nourishing(mut self, hit_points: u32) -> Self {
        self.heals = hit_points;
        self
    }

    /// The same kind of item, a weapon: `attack` more damage a blow, `speed`
    /// times the wielder's own blows a second, and `reach` more tiles of range.
    pub const fn weapon(mut self, attack: u32, speed: f32, reach: f32) -> Self {
        assert!(speed > 0.0, "a weapon must be of some speed");
        self.fitting = Some(Fitting::Weapon { attack, speed, reach });
        self
    }

    /// The same kind of item, for digging: `effort` a bout, one every `interval`
    /// seconds.
    pub const fn digger(mut self, effort: u32, interval: f32) -> Self {
        assert!(effort > 0 && interval > 0.0, "a digger must get somewhere");
        self.fitting = Some(Fitting::Digger { effort, interval });
        self
    }

    /// The same kind of item, for fishing: a catch every `interval` seconds.
    pub const fn rod(mut self, interval: f32) -> Self {
        assert!(interval > 0.0, "a rod must catch something some time");
        self.fitting = Some(Fitting::Rod { interval });
        self
    }

    /// The same kind of item, worn on `slot` to take `protection` percent off
    /// the damage from blows.
    pub const fn armor(mut self, slot: Slot, protection: u32) -> Self {
        assert!(matches!(slot, Slot::Head | Slot::Body | Slot::Feet), "armor goes on the body");
        self.fitting = Some(Fitting::Armor { slot, protection });
        self
    }

    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// What sort of thing it is.
    pub const fn category(&self) -> Category {
        match self.fitting {
            Some(Fitting::Weapon { .. }) => Category::Weapon,
            Some(Fitting::Digger { .. } | Fitting::Rod { .. }) => Category::Tool,
            Some(Fitting::Armor { .. }) => Category::Armor,
            None if self.chart => Category::Map,
            None if self.heals > 0 => Category::Food,
            None => Category::Other,
        }
    }

    /// Its [Category]'s picture followed by its name, as lists show it.
    pub fn label(&self) -> String {
        format!("{} {}", self.category().icon(), self.name)
    }

    /// What equipping it does, if it can be equipped.
    pub const fn fitting(&self) -> Option<Fitting> {
        self.fitting
    }

    /// Money worth, possibly zero.
    pub const fn value(&self) -> u32 {
        self.value
    }

    /// What the item is made of. Empty for pure junk.
    pub fn materials(&self) -> &[MaterialAmount] {
        self.materials
    }

    /// What one of them weighs, in grams: never less than 1.
    pub fn grams(&self) -> u32 {
        let materials = self.materials.iter().map(|part| part.grams.get());
        materials.fold(self.bulk, u32::saturating_add).max(1)
    }

    /// Whether several can share a stack.
    pub const fn stacks(&self) -> bool {
        self.stacks
    }

    /// Most that go in one stack: 1 for what does not stack, and otherwise the
    /// fewer the heavier, within [STACK_GRAMS] and [MAX_STACK].
    pub fn stack_limit(&self) -> u32 {
        if self.stacks {
            (STACK_GRAMS / self.grams()).clamp(1, MAX_STACK)
        } else {
            1
        }
    }

    /// Hit points eating it gives back; zero for what is not food.
    pub const fn heals(&self) -> u32 {
        self.heals
    }
}

/// The humble spoon.
pub const SPOON: ItemKind =
    ItemKind::new("spoon", 1, &[MaterialAmount::new(Material::Iron, 40)]).stacking();

/// What a critter leaves behind.
pub const RAW_MEAT: ItemKind =
    ItemKind::new("raw meat", 2, &[MaterialAmount::new(Material::Meat, 250)])
        .stacking()
        .nourishing(15);

/// Food that keeps, which traders may have along.
pub const DRIED_MEAT: ItemKind =
    ItemKind::new("dried meat", 4, &[MaterialAmount::new(Material::Meat, 100)])
        .stacking()
        .nourishing(25);

pub const IRON_SCRAP: ItemKind =
    ItemKind::new("iron scrap", 3, &[MaterialAmount::new(Material::Iron, 500)]).stacking();

/// What deep water gives up to whoever has the patience; worth more than
/// meat.
pub const RAW_FISH: ItemKind =
    ItemKind::new("raw fish", 4, &[MaterialAmount::new(Material::Meat, 300)])
        .stacking()
        .nourishing(15);

/// For fishing in deep water.
pub const FISHING_ROD: ItemKind = ItemKind::new(
    "fishing rod",
    8,
    &[MaterialAmount::new(Material::Wood, 500), MaterialAmount::new(Material::Leather, 50)],
)
.rod(6.0);

pub const PLANK: ItemKind =
    ItemKind::new("plank", 2, &[MaterialAmount::new(Material::Wood, 900)]).stacking();

pub const LEATHER_STRAP: ItemKind =
    ItemKind::new("leather strap", 2, &[MaterialAmount::new(Material::Leather, 150)]).stacking();

pub const BRASS_BUTTON: ItemKind =
    ItemKind::new("brass button", 1, &[MaterialAmount::new(Material::Brass, 10)]).stacking();

/// Pure junk: nothing in it is worth having.
pub const ODD_PEBBLE: ItemKind = ItemKind::new("odd pebble", 0, &[]).stacking().with_bulk(120);

/// Junk too unwieldy to stack.
pub const CRACKED_CAULDRON: ItemKind =
    ItemKind::new("cracked cauldron", 4, &[MaterialAmount::new(Material::Iron, 4_000)]);

/// Marks, once read, a spot where something is buried on the map it is found
/// on.
pub const TREASURE_MAP: ItemKind =
    ItemKind::new("treasure map", 12, &[]).stacking().with_bulk(20).chart();

/// What is buried is worth more than what is lying about.
pub const SILVER_GOBLET: ItemKind =
    ItemKind::new("silver goblet", 30, &[MaterialAmount::new(Material::Silver, 300)]);

pub const GOLD_RING: ItemKind =
    ItemKind::new("gold ring", 45, &[MaterialAmount::new(Material::Gold, 20)]).stacking();

pub const RUBY: ItemKind =
    ItemKind::new("ruby", 70, &[MaterialAmount::new(Material::Gem, 10)]).stacking();

/// Quick and short.
pub const RUSTY_KNIFE: ItemKind =
    ItemKind::new("rusty knife", 6, &[MaterialAmount::new(Material::Iron, 250)])
        .weapon(2, 1.3, 0.05);

/// Slow, and blunt.
pub const WOODEN_CLUB: ItemKind =
    ItemKind::new("wooden club", 5, &[MaterialAmount::new(Material::Wood, 1_200)])
        .weapon(4, 0.9, 0.15);

/// Reaches far, but is slow to bring about.
pub const SPEAR: ItemKind = ItemKind::new(
    "spear",
    9,
    &[MaterialAmount::new(Material::Wood, 1_100), MaterialAmount::new(Material::Iron, 200)],
)
.weapon(5, 0.8, 0.45);

/// Better than bare hands.
pub const SHOVEL: ItemKind = ItemKind::new(
    "shovel",
    10,
    &[MaterialAmount::new(Material::Wood, 900), MaterialAmount::new(Material::Iron, 900)],
)
.digger(2, 0.6);

/// Gets through rubble in fewer bouts, if each takes longer.
pub const PICKAXE: ItemKind = ItemKind::new(
    "pickaxe",
    16,
    &[MaterialAmount::new(Material::Wood, 800), MaterialAmount::new(Material::Iron, 1_800)],
)
.digger(3, 0.9);

pub const LEATHER_CAP: ItemKind =
    ItemKind::new("leather cap", 4, &[MaterialAmount::new(Material::Leather, 200)])
        .armor(Slot::Head, 5);

pub const IRON_HELM: ItemKind =
    ItemKind::new("iron helm", 14, &[MaterialAmount::new(Material::Iron, 1_200)])
        .armor(Slot::Head, 12);

pub const LEATHER_JERKIN: ItemKind =
    ItemKind::new("leather jerkin", 8, &[MaterialAmount::new(Material::Leather, 1_500)])
        .armor(Slot::Body, 10);

/// Armor made of what was lying about.
pub const SCRAP_BREASTPLATE: ItemKind =
    ItemKind::new("scrap breastplate", 22, &[MaterialAmount::new(Material::Iron, 4_000)])
        .armor(Slot::Body, 25);

pub const WORN_BOOTS: ItemKind =
    ItemKind::new("worn boots", 5, &[MaterialAmount::new(Material::Leather, 600)])
        .armor(Slot::Feet, 5);

/// Every kind of item there is, for finding one by its name.
pub const KINDS: [&ItemKind; 25] = [
    &RAW_FISH,
    &FISHING_ROD,
    &SPOON,
    &RAW_MEAT,
    &DRIED_MEAT,
    &IRON_SCRAP,
    &PLANK,
    &LEATHER_STRAP,
    &BRASS_BUTTON,
    &ODD_PEBBLE,
    &CRACKED_CAULDRON,
    &TREASURE_MAP,
    &SILVER_GOBLET,
    &GOLD_RING,
    &RUBY,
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

/// The kind of item called `name`, if there is one.
pub fn kind_named(name: &str) -> Option<&'static ItemKind> {
    KINDS.into_iter().find(|kind| kind.name == name)
}

// In a save an item kind is written as its name, and read back as the kind of
// that name. Renaming a kind thus breaks saves that have it.
impl serde::Serialize for ItemKind {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name)
    }
}

impl<'de> serde::Deserialize<'de> for &'static ItemKind {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = <std::borrow::Cow<'de, str>>::deserialize(deserializer)?;
        kind_named(&name)
            .ok_or_else(|| serde::de::Error::custom(format!("no such item: {name:?}")))
    }
}
