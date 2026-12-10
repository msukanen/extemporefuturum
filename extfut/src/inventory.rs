//! What somebody is carrying, in stacks. How much that may weigh is for the
//! carrier to say.

use crate::item::ItemKind;

/// One or more items of a kind, kept together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Stack {
    kind: &'static ItemKind,
    /// From 1 to the kind's [ItemKind::stack_limit].
    count: u32,
}

impl Stack {
    pub const fn kind(&self) -> &'static ItemKind {
        self.kind
    }

    pub const fn count(&self) -> u32 {
        self.count
    }

    /// What the whole stack weighs.
    pub fn grams(&self) -> u32 {
        self.kind.grams().saturating_mul(self.count)
    }
}

/// Stacks of items, in the order they were first picked up.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Inventory {
    stacks: Vec<Stack>,
}

impl Inventory {
    /// Nothing at all.
    pub const fn new() -> Self {
        Self { stacks: Vec::new() }
    }

    pub fn stacks(&self) -> &[Stack] {
        &self.stacks
    }

    pub fn is_empty(&self) -> bool {
        self.stacks.is_empty()
    }

    /// What it all weighs.
    pub fn grams(&self) -> u32 {
        self.stacks.iter().map(Stack::grams).fold(0, u32::saturating_add)
    }

    /// How many of a kind there are, across all its stacks.
    pub fn count(&self, kind: &ItemKind) -> u32 {
        self.stacks.iter().filter(|stack| stack.kind == kind).map(Stack::count).sum()
    }

    /// Takes in as many of up to `count` items as weigh no more than `room`
    /// grams, filling stacks already begun before starting others. Returns how
    /// many were taken.
    pub fn add(&mut self, kind: &'static ItemKind, count: u32, room: u32) -> u32 {
        let taken = count.min(room / kind.grams());
        let limit = kind.stack_limit();
        let mut left = taken;
        for stack in self.stacks.iter_mut().filter(|stack| stack.kind == kind) {
            let more = left.min(limit - stack.count);
            stack.count += more;
            left -= more;
        }
        while left > 0 {
            let count = left.min(limit);
            self.stacks.push(Stack { kind, count });
            left -= count;
        }
        taken
    }

    /// Takes up to `count` items out of stack number `index`, which is gone once
    /// empty. Returns what came out, or `None` if nothing did.
    pub fn remove(&mut self, index: usize, count: u32) -> Option<Stack> {
        let stack = self.stacks.get_mut(index)?;
        let out = Stack { kind: stack.kind, count: count.min(stack.count) };
        if out.count == 0 {
            return None;
        }
        stack.count -= out.count;
        if stack.count == 0 {
            self.stacks.remove(index);
        }
        Some(out)
    }
}
