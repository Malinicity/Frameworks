//! What stands on which cells, and moving a stack to a chosen cell of another
//! inventory.

use super::grid::{Placement, Taken, covers, footprint};
use super::{Inventory, Offer};
use crate::error::InventoryError;
use crate::ids::{ItemId, ItemProtoId};

impl Inventory {
    /// What a stack of the grid takes of it.
    fn taken_by(&self, id: ItemId) -> Option<Taken> {
        let item = self.get(id)?;
        item.at
            .zip(self.catalog.get(item.proto).map(|held| held.size))
    }

    /// The cells a stack takes across and down, as it is turned. `None` for a
    /// stack that is gone.
    #[must_use]
    pub fn footprint(&self, id: ItemId) -> Option<(u8, u8)> {
        let item = self.get(id)?;
        let size = self.catalog.get(item.proto)?.size;
        Some(footprint(size, item.at.is_some_and(|at| at.turned)))
    }

    /// The stack that covers the cell `x`, `y` of the grid.
    #[must_use]
    pub fn item_at(&self, x: u8, y: u8) -> Option<ItemId> {
        let found = self.iter().find(|(id, _)| {
            let taken = self.taken_by(*id);
            taken.is_some_and(|taken| covers(taken, x, y))
        });
        found.map(|(id, _)| id)
    }

    /// Whether the cells an item of `proto` takes at `at` are inside the grid
    /// and free, counting `moving`, a stack of this inventory, as gone. Weight
    /// and the number of stacks are not looked at. Allocates nothing.
    #[must_use]
    pub fn has_room_at(&self, proto: ItemProtoId, at: Placement, moving: Option<ItemId>) -> bool {
        let (Some(grid), Some(held)) = (self.rules.grid, self.catalog.get(proto)) else {
            return false;
        };
        let moving = moving.and_then(|id| self.taken_by(id));
        self.cells.is_free(grid, at, held.size, moving)
    }

    /// Moves a whole stack to a place of the grid of another inventory of the
    /// same catalog, as a stack of its own there. It stays here unless that
    /// place takes it. Returns its identity there.
    pub fn transfer_at(
        &mut self,
        id: ItemId,
        to: &mut Self,
        at: Placement,
    ) -> Result<ItemId, InventoryError> {
        if !std::rc::Rc::ptr_eq(&self.catalog, &to.catalog) {
            return Err(InventoryError::NoSuchPrototype);
        }
        let item = *self.get(id).ok_or(InventoryError::NoSuchItem)?;
        let offer = Offer {
            proto: item.proto,
            count: item.count,
            state: item.state,
        };
        let there = to.add_at(offer, at)?;
        // The stack was just read and nothing has changed here since.
        self.remove(id)?;
        Ok(there)
    }
}
