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
}

impl ItemKind {
    /// A kind of item that does not stack, which is what things such as armor
    /// call for. It weighs what its materials do.
    pub const fn new(name: &'static str, value: u32, materials: &'static [MaterialAmount]) -> Self {
        Self { name, value, materials, bulk: 0, stacks: false, heals: 0 }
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

    pub const fn name(&self) -> &'static str {
        self.name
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
