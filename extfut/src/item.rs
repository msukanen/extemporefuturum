//! Items and what they are made of.

use std::num::NonZeroU32;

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

/// The fixed properties shared by every item of one kind.
///
/// Plain money is not an item kind in this sense: it has no composition.
#[derive(Debug)]
pub struct ItemKind {
    name: &'static str,
    value: u32,
    materials: &'static [MaterialAmount],
    heals: u32,
}

impl ItemKind {
    pub const fn new(name: &'static str, value: u32, materials: &'static [MaterialAmount]) -> Self {
        Self { name, value, materials, heals: 0 }
    }

    /// The same kind of item, edible and giving back `hit_points`.
    pub const fn nourishing(mut self, hit_points: u32) -> Self {
        self.heals = hit_points;
        self
    }

    /// Hit points eating it gives back; zero for what is not food.
    pub const fn heals(&self) -> u32 {
        self.heals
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
}

/// The humble spoon.
pub const SPOON: ItemKind = ItemKind::new("spoon", 1, &[MaterialAmount::new(Material::Iron, 40)]);

/// What a critter leaves behind.
pub const RAW_MEAT: ItemKind =
    ItemKind::new("raw meat", 2, &[MaterialAmount::new(Material::Meat, 250)]).nourishing(15);
