//! The byte snapshot of an inventory: what a game's save record carries.

use super::grid::Placement;
use super::{Inventory, Item, Rules};
use crate::catalog::{Catalog, MAX_STATE};
use crate::error::InventoryError;
use crate::ids::ItemProtoId;
use snapshot::{Reader, SnapshotError, Writer};
use std::rc::Rc;

const KIND: u32 = u32::from_le_bytes(*b"INV1");
const VERSION: u16 = 2;
const BYTES_PER_ITEM: usize = 2 + 4 + 4 + 8 * MAX_STATE + 4;

fn refused(_: SnapshotError) -> InventoryError {
    InventoryError::BadRecord
}

impl Inventory {
    /// The most bytes a snapshot of an inventory with these rules can take.
    #[must_use]
    pub fn snapshot_limit(rules: &Rules) -> usize {
        72 + usize::from(rules.max_items) * BYTES_PER_ITEM
    }

    /// The whole content, with its revision.
    pub fn to_bytes(&self) -> Result<Vec<u8>, InventoryError> {
        let mut writer = Writer::new(KIND, VERSION);
        if self.catalog.schema() == 0 {
            return Err(InventoryError::BadRecord);
        }
        writer.u64(self.catalog.schema());
        writer.u64(self.revision);
        writer.u16(u16::try_from(self.len()).map_err(|_| InventoryError::BadRecord)?);
        for (id, item) in self.iter() {
            let len = self.shape(item.proto)?.state_len;
            writer.u16(id.index);
            writer.u32(item.proto.0);
            writer.u32(item.count);
            for value in item.state.iter().take(len) {
                writer.i64(*value);
            }
            writer.bool(item.at.is_some());
            if let Some(at) = item.at {
                writer.u8(at.x);
                writer.u8(at.y);
                writer.bool(at.turned);
            }
        }
        writer.finish().map_err(refused)
    }

    /// An inventory of this catalog and these rules from a snapshot, or the
    /// reason it cannot be one. Nothing of a refused record is kept.
    pub fn from_bytes(
        catalog: Rc<Catalog>,
        rules: Rules,
        bytes: &[u8],
    ) -> Result<Self, InventoryError> {
        let mut found = Self::new(catalog, rules).ok_or(InventoryError::BadRecord)?;
        let mut reader =
            Reader::open(bytes, KIND, VERSION, Self::snapshot_limit(&rules)).map_err(refused)?;
        let schema = reader.u64().map_err(refused)?;
        if reader.version() != VERSION || schema == 0 || schema != found.catalog.schema() {
            return Err(InventoryError::BadRecord);
        }
        found.revision = reader.u64().map_err(refused)?;
        for _ in 0..reader.u16().map_err(refused)? {
            let index = reader.u16().map_err(refused)?;
            let proto = ItemProtoId(reader.u32().map_err(refused)?);
            let count = reader.u32().map_err(refused)?;
            let shape = found.shape(proto)?;
            let mut state = found.proto_of(proto)?.state.defaults();
            for value in state.iter_mut().take(shape.state_len) {
                *value = reader.i64().map_err(refused)?;
            }
            let at = if reader.bool().map_err(refused)? {
                Some(Placement {
                    x: reader.u8().map_err(refused)?,
                    y: reader.u8().map_err(refused)?,
                    turned: reader.bool().map_err(refused)?,
                })
            } else {
                None
            };
            found.restore_item(
                index,
                shape,
                Item {
                    proto,
                    count,
                    state,
                    at,
                },
            )?;
        }
        reader.end().map_err(refused)?;
        Ok(found)
    }

    fn restore_item(
        &mut self,
        index: u16,
        shape: super::add::Shape,
        item: Item,
    ) -> Result<(), InventoryError> {
        let empty = self
            .slots
            .get(usize::from(index))
            .is_some_and(|slot| slot.item.is_none());
        let placed = match (self.rules.grid, item.at) {
            (Some(grid), Some(at)) => self.cells.is_free(grid, at, shape.size),
            (None, None) => true,
            _ => false,
        };
        let total = self.mass + u64::from(shape.mass.0) * u64::from(item.count);
        let heavy = self
            .rules
            .capacity
            .is_some_and(|capacity| total > u64::from(capacity.0));
        if !empty || !placed || heavy || item.count == 0 || item.count > shape.max_stack {
            return Err(InventoryError::BadRecord);
        }
        if let Some(at) = item.at {
            self.cells.mark(at, shape.size, true);
        }
        self.free.retain(|free| *free != index);
        if let Some(slot) = self.slots.get_mut(usize::from(index)) {
            slot.item = Some(item);
        }
        self.mass = total;
        Ok(())
    }
}
