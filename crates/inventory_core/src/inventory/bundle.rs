//! Several changes as one: crafting, trade and quest hand-ins.

use super::{Inventory, Offer};
use crate::error::InventoryError;
use crate::ids::ItemProtoId;

/// Units of a prototype to take, whatever their state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Need {
    pub proto: ItemProtoId,
    pub count: u32,
}

impl Inventory {
    pub(crate) fn take_units(&mut self, need: Need) -> Result<(), InventoryError> {
        if need.count == 0 {
            return Err(InventoryError::BadCount);
        }
        if self.count_of(need.proto) < need.count {
            return Err(InventoryError::NotEnough);
        }
        let mut left = need.count;
        while left > 0 {
            let Some((id, held)) = self
                .iter()
                .filter(|(_, item)| item.proto == need.proto)
                .map(|(id, item)| (id, item.count))
                .min_by_key(|(_, count)| *count)
            else {
                return Err(InventoryError::NotEnough);
            };
            let part = held.min(left);
            self.take(id, part)?;
            left -= part;
        }
        Ok(())
    }

    /// Whether `exchange` would succeed, changing nothing.
    pub fn can_exchange(&self, take: &[Need], give: &[Offer]) -> Result<(), InventoryError> {
        self.clone().exchange(take, give)
    }

    /// Takes the needed units and puts the offered ones in, all or nothing.
    pub fn exchange(&mut self, take: &[Need], give: &[Offer]) -> Result<(), InventoryError> {
        let backup = self.clone();
        let done = take
            .iter()
            .try_for_each(|need| self.take_units(*need))
            .and_then(|()| give.iter().try_for_each(|offer| self.add_units(*offer)));
        if done.is_err() {
            *self = backup;
        }
        done
    }
}
