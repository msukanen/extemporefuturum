//! What somebody has equipped: a weapon, a digging tool and armor, one item in
//! each place. Equipped things stay part of the load.

use crate::combat::{Gear, MOST_PROTECTION};
use crate::item::{Fitting, ItemKind, Slot};

/// What digging amounts to, and how often.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Digger {
    /// How much of a rubble's effort one bout takes off.
    pub effort: u32,
    /// Seconds from one bout to the next.
    pub interval: f32,
}

/// What anyone digs with when they have nothing better.
pub const BARE_HANDS: Digger = Digger { effort: 1, interval: 0.8 };

/// The items equipped, by [Slot].
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Equipment {
    worn: [Option<&'static ItemKind>; Slot::ALL.len()],
}

impl Equipment {
    /// Nothing at all.
    pub const fn new() -> Self {
        Self { worn: [None; Slot::ALL.len()] }
    }

    /// What is in `slot`, if anything.
    pub fn worn(&self, slot: Slot) -> Option<&'static ItemKind> {
        self.worn[slot.index()]
    }

    /// Everything equipped, in the order of [Slot::ALL].
    pub fn items(&self) -> impl Iterator<Item = (Slot, &'static ItemKind)> {
        Slot::ALL.into_iter().filter_map(|slot| Some((slot, self.worn(slot)?)))
    }

    pub fn is_empty(&self) -> bool {
        self.worn.iter().all(Option::is_none)
    }

    /// What it all weighs.
    pub fn grams(&self) -> u32 {
        self.items().map(|(_, kind)| kind.grams()).fold(0, u32::saturating_add)
    }

    /// Puts `kind` in the place it belongs, and returns what was there before.
    /// Nothing happens to what cannot be equipped.
    pub(crate) fn put(&mut self, kind: &'static ItemKind) -> Result<Option<&'static ItemKind>, ()> {
        let slot = kind.fitting().ok_or(())?.slot();
        Ok(self.worn[slot.index()].replace(kind))
    }

    /// Takes what is in `slot` out of it.
    pub(crate) fn take(&mut self, slot: Slot) -> Option<&'static ItemKind> {
        self.worn[slot.index()].take()
    }

    /// What all of it adds up to for a fight.
    pub fn gear(&self) -> Gear {
        let mut gear = Gear::NONE;
        for (_, kind) in self.items() {
            match kind.fitting() {
                Some(Fitting::Weapon { attack, speed, reach }) => {
                    gear.attack = attack;
                    gear.speed = speed;
                    gear.reach = reach;
                }
                Some(Fitting::Armor { protection, .. }) => {
                    gear.protection = (gear.protection + protection).min(MOST_PROTECTION);
                }
                _ => {}
            }
        }
        gear
    }

    /// How good what is in `slot` is at its job, as [Fitting::worth] has it;
    /// empty-handed, that of bare hands for digging and nothing for the rest.
    pub fn worth_in(&self, slot: Slot) -> f32 {
        match self.worn(slot).and_then(ItemKind::fitting) {
            Some(fitting) => fitting.worth(),
            None if slot == Slot::Tool => {
                Fitting::Digger { effort: BARE_HANDS.effort, interval: BARE_HANDS.interval }.worth()
            }
            None => 0.0,
        }
    }

    /// What they dig with: the tool, or else their bare hands.
    pub fn digger(&self) -> Digger {
        match self.worn(Slot::Tool).and_then(ItemKind::fitting) {
            Some(Fitting::Digger { effort, interval }) => Digger { effort, interval },
            _ => BARE_HANDS,
        }
    }
}
