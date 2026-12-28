//! Putting items in: one new stack, or units merged into what is there.

use super::grid::Placement;
use super::{Inventory, Item, Offer};
use crate::catalog::MAX_STATE;
use crate::error::InventoryError;
use crate::ids::{ItemId, Mass};

/// What of a prototype the planning needs, copied out of the catalog.
#[derive(Clone, Copy)]
pub(super) struct Shape {
    pub size: (u8, u8),
    pub mass: Mass,
    pub max_stack: u32,
    pub state_len: usize,
}

pub(super) fn same_state(a: &[i64; MAX_STATE], b: &[i64; MAX_STATE], len: usize) -> bool {
    a.get(..len) == b.get(..len)
}

impl Inventory {
    pub(super) fn shape(&self, proto: crate::ids::ItemProtoId) -> Result<Shape, InventoryError> {
        let found = self.proto_of(proto)?;
        Ok(Shape {
            size: found.size,
            mass: found.mass,
            max_stack: found.max_stack,
            state_len: found.state.len(),
        })
    }

    fn weighs(&self, shape: Shape, count: u32) -> Result<(), InventoryError> {
        let added = u64::from(shape.mass.0) * u64::from(count);
        match self.rules.capacity {
            Some(capacity) if self.mass + added > u64::from(capacity.0) => {
                Err(InventoryError::TooHeavy)
            }
            _ => Ok(()),
        }
    }

    /// Makes the item; every limit was checked by the caller.
    pub(super) fn insert(
        &mut self,
        shape: Shape,
        offer: Offer,
        at: Option<Placement>,
    ) -> Option<ItemId> {
        let index = self.free.pop()?;
        let slot = self.slots.get_mut(usize::from(index))?;
        slot.item = Some(Item {
            proto: offer.proto,
            count: offer.count,
            state: offer.state,
            at,
        });
        if let Some(at) = at {
            self.cells.mark(at, shape.size, true);
        }
        self.mass += u64::from(shape.mass.0) * u64::from(offer.count);
        self.revision += 1;
        Some(ItemId {
            index,
            generation: slot.generation,
        })
    }

    fn check_new(&self, offer: &Offer) -> Result<Shape, InventoryError> {
        let shape = self.shape(offer.proto)?;
        if offer.count == 0 || offer.count > shape.max_stack {
            return Err(InventoryError::BadCount);
        }
        if self.free.is_empty() {
            return Err(InventoryError::Full);
        }
        self.weighs(shape, offer.count)?;
        Ok(shape)
    }

    /// Puts one new stack where it fits, without merging it into another.
    pub fn add(&mut self, offer: Offer) -> Result<ItemId, InventoryError> {
        let shape = self.check_new(&offer)?;
        let at = match self.rules.grid {
            Some(grid) => Some(
                self.cells
                    .find(grid, shape.size)
                    .ok_or(InventoryError::NoRoom)?,
            ),
            None => None,
        };
        self.insert(shape, offer, at).ok_or(InventoryError::Full)
    }

    /// Puts one new stack at a place of the grid.
    pub fn add_at(&mut self, offer: Offer, at: Placement) -> Result<ItemId, InventoryError> {
        let shape = self.check_new(&offer)?;
        let grid = self.rules.grid.ok_or(InventoryError::NoGrid)?;
        if at.turned && !grid.may_turn {
            return Err(InventoryError::BadPlace);
        }
        if !self.cells.is_free(grid, at, shape.size, None) {
            return Err(InventoryError::NoRoom);
        }
        self.insert(shape, offer, Some(at))
            .ok_or(InventoryError::Full)
    }

    fn compatible_room(&self, offer: &Offer, shape: Shape) -> u32 {
        self.iter()
            .filter(|(_, item)| {
                item.proto == offer.proto && same_state(&item.state, &offer.state, shape.state_len)
            })
            .fold(0, |room, (_, item)| {
                room.saturating_add(shape.max_stack.saturating_sub(item.count))
            })
    }

    /// Finds and marks places for `stacks` new stacks; marks nothing on failure.
    fn plan_places(&mut self, shape: Shape, stacks: u32) -> Result<(), InventoryError> {
        self.planned.clear();
        if usize::try_from(stacks).map_or(true, |wanted| wanted > self.free.len()) {
            return Err(InventoryError::Full);
        }
        let Some(grid) = self.rules.grid else {
            return Ok(());
        };
        for _ in 0..stacks {
            let Some(at) = self.cells.find(grid, shape.size) else {
                self.release_plan(shape);
                return Err(InventoryError::NoRoom);
            };
            self.cells.mark(at, shape.size, true);
            self.planned.push(at);
        }
        Ok(())
    }

    fn release_plan(&mut self, shape: Shape) {
        for at in self.planned.drain(..) {
            self.cells.mark(at, shape.size, false);
        }
    }

    /// Adds units, filling the stacks that match first and starting new
    /// stacks for the rest. All of it goes in, or none of it.
    pub fn add_units(&mut self, offer: Offer) -> Result<(), InventoryError> {
        let shape = self.shape(offer.proto)?;
        if offer.count == 0 {
            return Err(InventoryError::BadCount);
        }
        self.weighs(shape, offer.count)?;
        let room = self.compatible_room(&offer, shape).min(offer.count);
        let rest = offer.count - room;
        self.plan_places(shape, rest.div_ceil(shape.max_stack))?;
        let mut merged = room;
        for slot in &mut self.slots {
            let Some(item) = slot.item.as_mut() else {
                continue;
            };
            if merged == 0 {
                break;
            }
            if item.proto == offer.proto && same_state(&item.state, &offer.state, shape.state_len) {
                let moved = shape.max_stack.saturating_sub(item.count).min(merged);
                item.count += moved;
                merged -= moved;
            }
        }
        self.mass += u64::from(shape.mass.0) * u64::from(room);
        let mut left = rest;
        let mut places = std::mem::take(&mut self.planned);
        let mut at = places.drain(..);
        while left > 0 {
            let count = left.min(shape.max_stack);
            self.insert(shape, Offer { count, ..offer }, at.next());
            left -= count;
        }
        drop(at);
        self.planned = places;
        self.revision += 1;
        Ok(())
    }

    /// How many units of this prototype and state fit now, counting the
    /// stacks they would join, the cells, the items and the weight left.
    pub fn space_for(&mut self, offer: &Offer) -> Result<u32, InventoryError> {
        let shape = self.shape(offer.proto)?;
        let partial = self.compatible_room(offer, shape);
        let fresh;
        if let Some(grid) = self.rules.grid {
            self.planned.clear();
            while self.planned.len() < self.free.len() {
                let Some(at) = self.cells.find(grid, shape.size) else {
                    break;
                };
                self.cells.mark(at, shape.size, true);
                self.planned.push(at);
            }
            fresh = u32::try_from(self.planned.len()).map_err(|_| InventoryError::Full)?;
            self.release_plan(shape);
        } else {
            fresh = u32::try_from(self.free.len()).map_err(|_| InventoryError::Full)?;
        }
        let by_cells = partial.saturating_add(fresh.saturating_mul(shape.max_stack));
        let by_weight = match (self.rules.capacity, shape.mass.0) {
            (Some(capacity), unit) if unit > 0 => {
                let left = u64::from(capacity.0).saturating_sub(self.mass) / u64::from(unit);
                let Ok(left) = u32::try_from(left) else {
                    return Ok(by_cells);
                };
                left
            }
            _ => u32::MAX,
        };
        Ok(by_cells.min(by_weight))
    }
}
