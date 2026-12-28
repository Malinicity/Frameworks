//! The bag definitions an inventory can be made with or changed to: an upgrade of a
//! backpack or a stash, which keeps everything it holds or does not happen.

use super::grid::{Cells, Grid, Placement};
use super::{Inventory, Rules, Slot};
use crate::catalog::Catalog;
use crate::error::InventoryError;
use crate::ids::BagId;
use std::rc::Rc;

/// The definitions of one inventory. The one it was made with is not part of a saved
/// record, so what the content says about it applies to games saved before.
#[derive(Clone, Copy, Debug)]
pub(super) struct Definitions {
    pub(super) made: Option<BagId>,
    pub(super) made_rules: Rules,
    pub(super) current: Option<BagId>,
}

/// Where an item stands after the change: its number, its size and its place.
struct Stands {
    index: u16,
    size: (u8, u8),
    at: Option<Placement>,
}

/// Places the items that have none, largest first. `false` when one does not fit.
fn seat(cells: &mut Cells, grid: Grid, stands: &mut [Stands]) -> bool {
    let area = |size: (u8, u8)| u32::from(size.0) * u32::from(size.1);
    let mut waiting: Vec<&mut Stands> = stands.iter_mut().filter(|it| it.at.is_none()).collect();
    waiting.sort_by_key(|it| std::cmp::Reverse(area(it.size)));
    waiting.into_iter().all(|it| {
        it.at = cells.find(grid, it.size);
        if let Some(at) = it.at {
            cells.mark(at, it.size, true);
        }
        it.at.is_some()
    })
}

impl Inventory {
    /// An empty inventory of a definition of the catalog; `None` when there is no such
    /// definition or its rules hold nothing.
    #[must_use]
    pub fn defined(catalog: Rc<Catalog>, id: BagId) -> Option<Self> {
        let rules = catalog.bag(id)?;
        let mut made = Self::new(catalog, rules)?;
        made.definitions.made = Some(id);
        made.definitions.current = Some(id);
        Some(made)
    }

    /// The definition it has now; `None` when it was made from rules alone.
    #[must_use]
    pub fn definition(&self) -> Option<BagId> {
        self.definitions.current
    }

    /// The definition a saved record must name: the one it was changed to, if it was.
    pub(super) fn changed_definition(&self) -> Option<BagId> {
        let definitions = self.definitions;
        definitions
            .current
            .filter(|_| definitions.current != definitions.made)
    }

    /// An empty inventory as this one was made, which a saved record is read into.
    pub(super) fn blank(&self) -> Option<Self> {
        let mut blank = Self::new(Rc::clone(&self.catalog), self.definitions.made_rules)?;
        blank.definitions.made = self.definitions.made;
        blank.definitions.current = self.definitions.made;
        Some(blank)
    }

    /// An empty inventory as this one was made, holding the definition `id`.
    pub(super) fn blank_of(&self, id: BagId) -> Option<Self> {
        let mut blank = Self::new(Rc::clone(&self.catalog), self.catalog.bag(id)?)?;
        blank.definitions = Definitions {
            current: Some(id),
            ..self.definitions
        };
        Some(blank)
    }

    /// The most items any definition it can have holds.
    pub(super) fn most_items(&self) -> u16 {
        let made = self.definitions.made_rules.max_items;
        made.max(self.rules.max_items)
            .max(self.catalog.most_items())
    }

    /// Changes to another definition of the catalog. Everything held stays, on its cells
    /// where they are still free and elsewhere if not; nothing changes when it cannot.
    pub fn redefine(&mut self, id: BagId) -> Result<(), InventoryError> {
        if self.definitions.current == Some(id) {
            return Ok(());
        }
        let rules = self
            .catalog
            .bag(id)
            .filter(|rules| rules.max_items > 0 && rules.grid.is_none_or(|grid| grid.is_valid()))
            .ok_or(InventoryError::NoSuchDefinition)?;
        if self.len() > usize::from(rules.max_items) {
            return Err(InventoryError::Full);
        }
        if rules
            .capacity
            .is_some_and(|capacity| self.mass > u64::from(capacity.0))
        {
            return Err(InventoryError::TooHeavy);
        }
        let (cells, places) = self.arrange(rules.grid)?;
        self.commit(rules, cells, &places);
        self.definitions.current = Some(id);
        self.revision += 1;
        Ok(())
    }

    /// The cells and the place of every item on a grid, without touching anything.
    fn arrange(&self, grid: Option<Grid>) -> Result<(Cells, Vec<Stands>), InventoryError> {
        let mut cells = Cells::new(grid);
        let mut stands = Vec::with_capacity(self.len());
        for (id, item) in self.iter() {
            let size = self.proto_of(item.proto)?.size;
            let kept = grid
                .zip(item.at)
                .and_then(|(grid, at)| cells.is_free(grid, at, size, None).then_some(at));
            if let Some(at) = kept {
                cells.mark(at, size, true);
            }
            stands.push(Stands {
                index: id.index,
                size,
                at: kept,
            });
        }
        let Some(grid) = grid else {
            return Ok((cells, stands));
        };
        if seat(&mut cells, grid, &mut stands) {
            return Ok((cells, stands));
        }
        // What is left does not fit around what stayed: everything is packed again.
        cells.clear();
        stands.iter_mut().for_each(|it| it.at = None);
        if seat(&mut cells, grid, &mut stands) {
            Ok((cells, stands))
        } else {
            Err(InventoryError::NoRoom)
        }
    }

    /// Takes the new rules. The arena never shrinks, so the identity of an item that was
    /// removed stays refused; items numbered past the new limit take free numbers below it.
    fn commit(&mut self, rules: Rules, cells: Cells, places: &[Stands]) {
        let limit = rules.max_items;
        let wanted = usize::from(limit);
        if self.slots.len() < wanted {
            self.slots.resize_with(wanted, || Slot {
                generation: 0,
                item: None,
            });
        }
        for stands in places {
            let from = usize::from(stands.index);
            let Some(mut item) = self.slots.get(from).and_then(|slot| slot.item) else {
                continue;
            };
            item.at = stands.at;
            let low = self.slots.iter().take(wanted);
            let to = if stands.index < limit {
                from
            } else {
                // There is one: no more items are held than the limit.
                let free = { low }.position(|slot| slot.item.is_none());
                let Some(free) = free else { continue };
                if let Some(old) = self.slots.get_mut(from) {
                    old.item = None;
                    old.generation = old.generation.wrapping_add(1);
                }
                free
            };
            if let Some(slot) = self.slots.get_mut(to) {
                slot.item = Some(item);
            }
        }
        let empty = (0..limit).rev().filter(|index| {
            self.slots
                .get(usize::from(*index))
                .is_some_and(|slot| slot.item.is_none())
        });
        self.free = empty.collect();
        self.planned = Vec::with_capacity(wanted);
        self.rules = rules;
        self.cells = cells;
    }
}
