//! One inventory: an arena of items, the cells they take and their weight.

mod add;
mod bundle;
mod definition;
mod edit;
mod grid;
mod persist;
mod place;
mod sort;

// The record of what is worn reads the bag of the same version.
#[cfg(feature = "gas")]
pub(crate) use persist::{SIGNED, VERSION};

use crate::catalog::{Catalog, MAX_STATE};
use crate::error::InventoryError;
use crate::ids::{ItemId, ItemProtoId, Mass};
pub use bundle::Need;
use definition::Definitions;
use grid::Cells;
pub use grid::{Grid, Placement};
use std::rc::Rc;

/// What an inventory may hold, fixed when it is made.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rules {
    /// The cells, or none for a bag counted only by items and weight.
    pub grid: Option<Grid>,
    /// Heaviest total, or none.
    pub capacity: Option<Mass>,
    /// Most items (stacks) it holds; fixes the arena.
    pub max_items: u16,
}

/// A stack of identical items.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Item {
    pub proto: ItemProtoId,
    pub count: u32,
    pub state: [i64; MAX_STATE],
    pub at: Option<Placement>,
}

/// Units of a prototype to put in, with the state they start with.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Offer {
    pub proto: ItemProtoId,
    pub count: u32,
    pub state: [i64; MAX_STATE],
}

#[derive(Clone, Debug)]
struct Slot {
    generation: u16,
    item: Option<Item>,
}

/// The items of one owner.
#[derive(Debug)]
pub struct Inventory {
    catalog: Rc<Catalog>,
    rules: Rules,
    slots: Vec<Slot>,
    free: Vec<u16>,
    cells: Cells,
    mass: u64,
    revision: u64,
    /// Places held while an addition is being planned; kept to avoid allocating.
    planned: Vec<Placement>,
    definitions: Definitions,
}

/// A copy keeps the room for every item its rules allow, and taking another
/// content into it allocates nothing: what works on a copy and commits it
/// stays as warm as the original.
impl Clone for Inventory {
    fn clone(&self) -> Self {
        let room = usize::from(self.rules.max_items);
        let mut copy = Self {
            catalog: Rc::clone(&self.catalog),
            rules: self.rules,
            slots: Vec::with_capacity(room),
            free: Vec::with_capacity(room),
            cells: self.cells.clone(),
            mass: 0,
            revision: 0,
            planned: Vec::with_capacity(room),
            definitions: self.definitions,
        };
        copy.clone_from(self);
        copy
    }

    fn clone_from(&mut self, source: &Self) {
        self.catalog.clone_from(&source.catalog);
        self.rules = source.rules;
        self.definitions = source.definitions;
        self.slots.clone_from(&source.slots);
        self.free.clone_from(&source.free);
        self.cells.clone_from(&source.cells);
        self.mass = source.mass;
        self.revision = source.revision;
        self.planned.clear();
        self.planned.reserve(usize::from(source.rules.max_items));
    }
}

impl Inventory {
    /// `None` when the grid is out of range or no item may be held.
    #[must_use]
    pub fn new(catalog: Rc<Catalog>, rules: Rules) -> Option<Self> {
        if rules.max_items == 0 || rules.grid.is_some_and(|grid| !grid.is_valid()) {
            return None;
        }
        let slots = (0..rules.max_items)
            .map(|_| Slot {
                generation: 0,
                item: None,
            })
            .collect();
        Some(Self {
            cells: Cells::new(rules.grid),
            free: (0..rules.max_items).rev().collect(),
            planned: Vec::with_capacity(usize::from(rules.max_items)),
            definitions: Definitions {
                made: None,
                made_rules: rules,
                current: None,
            },
            catalog,
            rules,
            slots,
            mass: 0,
            revision: 0,
        })
    }

    /// An offer of `count` units with the prototype's starting state.
    #[must_use]
    pub fn offer(&self, proto: ItemProtoId, count: u32) -> Option<Offer> {
        let defaults = self.catalog.get(proto)?.state.defaults();
        Some(Offer {
            proto,
            count,
            state: defaults,
        })
    }

    #[must_use]
    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    #[must_use]
    pub fn catalog(&self) -> &Rc<Catalog> {
        &self.catalog
    }

    #[must_use]
    pub fn get(&self, id: ItemId) -> Option<&Item> {
        let slot = self.slots.get(id.index())?;
        if slot.generation != id.generation {
            return None;
        }
        slot.item.as_ref()
    }

    /// The items in arena order.
    pub fn iter(&self) -> impl Iterator<Item = (ItemId, &Item)> {
        self.slots.iter().enumerate().filter_map(|(index, slot)| {
            let item = slot.item.as_ref()?;
            let index = u16::try_from(index).ok()?;
            Some((
                ItemId {
                    index,
                    generation: slot.generation,
                },
                item,
            ))
        })
    }

    /// Items held.
    #[must_use]
    pub fn len(&self) -> usize {
        usize::from(self.rules.max_items) - self.free.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.free.len() == usize::from(self.rules.max_items)
    }

    /// Total weight, exact.
    #[must_use]
    pub fn mass(&self) -> Mass {
        let Ok(total) = u32::try_from(self.mass) else {
            return Mass(u32::MAX);
        };
        Mass(total)
    }

    /// Occupied grid cells.
    #[must_use]
    pub fn occupied_cells(&self) -> u32 {
        self.cells.occupied()
    }

    /// Counts every successful change; a client compares it to know what it lacks.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Units of a prototype held, in all its stacks; it stops at `u32::MAX`.
    #[must_use]
    pub fn count_of(&self, proto: ItemProtoId) -> u32 {
        self.iter()
            .filter(|(_, item)| item.proto == proto)
            .fold(0, |total, (_, item)| total.saturating_add(item.count))
    }

    pub(crate) fn proto_of(
        &self,
        proto: ItemProtoId,
    ) -> Result<&crate::catalog::ItemPrototype, InventoryError> {
        self.catalog
            .get(proto)
            .ok_or(InventoryError::NoSuchPrototype)
    }
}
