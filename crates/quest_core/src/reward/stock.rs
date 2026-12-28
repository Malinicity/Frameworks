//! The items a reward moves over the inventory that pays it and those it may
//! also take from, with what they were before.

use inventory_core::{Inventory, InventoryError, Need, Offer};

/// Inventories changed by a reward that can still be put back.
pub(super) struct Moved<'a> {
    first: &'a mut Inventory,
    others: &'a mut [Inventory],
    before: (Inventory, Vec<Inventory>),
}

impl<'a> Moved<'a> {
    /// Takes `take` out of `first` and then `others`, and puts `give` into `first`: all of it,
    /// or nothing changes anywhere.
    pub(super) fn items(
        first: &'a mut Inventory,
        others: &'a mut [Inventory],
        take: &[Need],
        give: &[Offer],
    ) -> Result<Self, InventoryError> {
        let before = (first.clone(), others.to_vec());
        let mut moved = Self {
            first,
            others,
            before,
        };
        match moved.exchange(take, give) {
            Ok(()) => Ok(moved),
            Err(refused) => {
                moved.undo();
                Err(refused)
            }
        }
    }

    fn exchange(&mut self, take: &[Need], give: &[Offer]) -> Result<(), InventoryError> {
        let mut own: Vec<Need> = Vec::with_capacity(take.len());
        for need in take {
            // Two needs may ask for one prototype: what the earlier ones claim is gone.
            let claimed = own
                .iter()
                .filter(|held| held.proto == need.proto)
                .fold(0_u32, |all, held| all.saturating_add(held.count));
            let mut missing = need.count;
            let free = self.first.count_of(need.proto).saturating_sub(claimed);
            let part = missing.min(free);
            missing -= part;
            // A need of nothing is left for the exchange to refuse.
            if part > 0 || need.count == 0 {
                own.push(Need {
                    proto: need.proto,
                    count: part,
                });
            }
            for other in &mut *self.others {
                let part = missing.min(other.count_of(need.proto));
                if part > 0 {
                    let out = Need {
                        proto: need.proto,
                        count: part,
                    };
                    other.exchange(&[out], &[])?;
                    missing -= part;
                }
            }
            if missing > 0 {
                return Err(InventoryError::NotEnough);
            }
        }
        self.first.exchange(&own, give)
    }

    /// Puts every inventory back as it was.
    pub(super) fn undo(self) {
        let (first, others) = self.before;
        *self.first = first;
        for (held, was) in self.others.iter_mut().zip(others) {
            *held = was;
        }
    }
}
