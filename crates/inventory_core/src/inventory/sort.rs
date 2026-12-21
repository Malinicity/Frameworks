//! Packing a grid again, biggest items first.

use super::Inventory;
use crate::error::InventoryError;

impl Inventory {
    /// Places every item again, largest first. Nothing moves if one cannot be
    /// placed.
    pub fn sort(&mut self) -> Result<(), InventoryError> {
        let Some(grid) = self.rules.grid else {
            return Ok(());
        };
        let mut order: Vec<_> = self
            .iter()
            .filter_map(|(id, item)| {
                let size = self.catalog.get(item.proto)?.size;
                Some((id, item.proto, u32::from(size.0) * u32::from(size.1), size))
            })
            .collect();
        order.sort_by(|a, b| b.2.cmp(&a.2).then(a.1.cmp(&b.1)));
        let backup = self.clone();
        self.cells.clear();
        for (id, _, _, size) in order {
            let Some(at) = self.cells.find(grid, size) else {
                *self = backup;
                return Err(InventoryError::NoRoom);
            };
            self.cells.mark(at, size, true);
            if let Some(item) = self
                .slots
                .get_mut(id.index())
                .and_then(|slot| slot.item.as_mut())
            {
                item.at = Some(at);
            }
        }
        self.revision += 1;
        Ok(())
    }
}
