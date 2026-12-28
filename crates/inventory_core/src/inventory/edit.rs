//! Taking items out and changing where and how they sit.

use super::add::{Shape, same_state};
use super::grid::Placement;
use super::{Inventory, Item, Offer};
use crate::error::InventoryError;
use crate::ids::ItemId;

impl Inventory {
    fn live(&self, id: ItemId) -> Result<(Item, Shape), InventoryError> {
        let item = *self.get(id).ok_or(InventoryError::NoSuchItem)?;
        Ok((item, self.shape(item.proto)?))
    }

    fn item_mut(&mut self, id: ItemId) -> Option<&mut Item> {
        self.slots.get_mut(id.index())?.item.as_mut()
    }

    /// Takes a whole stack out and returns what it held.
    pub fn remove(&mut self, id: ItemId) -> Result<Item, InventoryError> {
        let (item, shape) = self.live(id)?;
        if let Some(at) = item.at {
            self.cells.mark(at, shape.size, false);
        }
        self.mass = self
            .mass
            .saturating_sub(u64::from(shape.mass.0) * u64::from(item.count));
        if let Some(slot) = self.slots.get_mut(id.index()) {
            slot.item = None;
            slot.generation = slot.generation.wrapping_add(1);
        }
        self.free.push(id.index);
        self.revision += 1;
        Ok(item)
    }

    /// Takes `count` units from a stack; the stack goes when it is empty.
    pub fn take(&mut self, id: ItemId, count: u32) -> Result<(), InventoryError> {
        let (item, shape) = self.live(id)?;
        if count == 0 {
            return Err(InventoryError::BadCount);
        }
        if count > item.count {
            return Err(InventoryError::NotEnough);
        }
        if count == item.count {
            return self.remove(id).map(drop);
        }
        if let Some(held) = self.item_mut(id) {
            held.count -= count;
        }
        self.mass = self
            .mass
            .saturating_sub(u64::from(shape.mass.0) * u64::from(count));
        self.revision += 1;
        Ok(())
    }

    /// Moves a stack to another place of the grid, turned or not.
    pub fn move_to(&mut self, id: ItemId, to: Placement) -> Result<(), InventoryError> {
        let (item, shape) = self.live(id)?;
        let grid = self.rules.grid.ok_or(InventoryError::NoGrid)?;
        if to.turned && !grid.may_turn {
            return Err(InventoryError::BadPlace);
        }
        let from = item.at.ok_or(InventoryError::NoGrid)?;
        if !self
            .cells
            .is_free(grid, to, shape.size, Some((from, shape.size)))
        {
            return Err(InventoryError::NoRoom);
        }
        self.cells.mark(from, shape.size, false);
        self.cells.mark(to, shape.size, true);
        if let Some(held) = self.item_mut(id) {
            held.at = Some(to);
        }
        self.revision += 1;
        Ok(())
    }

    /// Turns a stack a quarter where it stands.
    pub fn rotate(&mut self, id: ItemId) -> Result<(), InventoryError> {
        let (item, _) = self.live(id)?;
        let at = item.at.ok_or(InventoryError::NoGrid)?;
        self.move_to(
            id,
            Placement {
                turned: !at.turned,
                ..at
            },
        )
    }

    /// Splits `count` units off into a new stack of their own.
    pub fn split(&mut self, id: ItemId, count: u32) -> Result<ItemId, InventoryError> {
        let (item, shape) = self.live(id)?;
        if count == 0 || count >= item.count {
            return Err(InventoryError::BadCount);
        }
        if self.free.is_empty() {
            return Err(InventoryError::Full);
        }
        let at = match self.rules.grid {
            Some(grid) => Some(
                self.cells
                    .find(grid, shape.size)
                    .ok_or(InventoryError::NoRoom)?,
            ),
            None => None,
        };
        if let Some(held) = self.item_mut(id) {
            held.count -= count;
        }
        self.mass = self
            .mass
            .saturating_sub(u64::from(shape.mass.0) * u64::from(count));
        let part = Offer {
            proto: item.proto,
            count,
            state: item.state,
        };
        self.insert(shape, part, at).ok_or(InventoryError::Full)
    }

    /// The stack `from`, its shape and how many of its units `into` takes, or why it takes
    /// none. This is the one rule of merging.
    fn merging(&self, from: ItemId, into: ItemId) -> Result<(Item, Shape, u32), InventoryError> {
        let (source, shape) = self.live(from)?;
        let (target, _) = self.live(into)?;
        if from == into
            || source.proto != target.proto
            || !same_state(&source.state, &target.state, shape.state_len)
        {
            return Err(InventoryError::Incompatible);
        }
        let moved = shape
            .max_stack
            .saturating_sub(target.count)
            .min(source.count);
        if moved == 0 {
            return Err(InventoryError::NoRoom);
        }
        Ok((source, shape, moved))
    }

    /// Whether `merge` would move units of `from` into `into`. Allocates nothing.
    #[must_use]
    pub fn can_merge(&self, from: ItemId, into: ItemId) -> bool {
        self.merging(from, into).is_ok()
    }

    /// Moves units of `from` into `into` up to the stack limit; `from` goes if
    /// it is emptied.
    pub fn merge(&mut self, from: ItemId, into: ItemId) -> Result<(), InventoryError> {
        let (source, shape, moved) = self.merging(from, into)?;
        if let Some(held) = self.item_mut(into) {
            held.count += moved;
        }
        if moved == source.count {
            let cells = source.at;
            if let Some(at) = cells {
                self.cells.mark(at, shape.size, false);
            }
            if let Some(slot) = self.slots.get_mut(from.index()) {
                slot.item = None;
                slot.generation = slot.generation.wrapping_add(1);
            }
            self.free.push(from.index);
        } else if let Some(held) = self.item_mut(from) {
            held.count -= moved;
        }
        self.revision += 1;
        Ok(())
    }

    /// Writes a state slot of one item (durability, charges, ...); a change of
    /// state can make the stack unable to merge with its neighbours, which is
    /// why it is split by the caller first.
    pub fn set_state(&mut self, id: ItemId, slot: usize, value: i64) -> Result<(), InventoryError> {
        let (item, shape) = self.live(id)?;
        if slot >= shape.state_len {
            return Err(InventoryError::BadCount);
        }
        if item.count > 1 {
            return Err(InventoryError::Incompatible);
        }
        if let Some(cell) = self.item_mut(id).and_then(|held| held.state.get_mut(slot)) {
            *cell = value;
        }
        self.revision += 1;
        Ok(())
    }

    /// Moves a stack to another inventory of the same catalog, merging it
    /// there; it stays here unless all of it fits there.
    pub fn transfer(&mut self, id: ItemId, to: &mut Self) -> Result<(), InventoryError> {
        if !std::rc::Rc::ptr_eq(&self.catalog, &to.catalog) {
            return Err(InventoryError::NoSuchPrototype);
        }
        let (item, _) = self.live(id)?;
        to.add_units(Offer {
            proto: item.proto,
            count: item.count,
            state: item.state,
        })?;
        self.remove(id).map(drop)
    }
}
