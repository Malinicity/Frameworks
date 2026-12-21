//! Attributes bounded by other attributes: every value is settled, limits
//! first, before anything is written.

use super::{AttributeError, Attributes, BaseWrite, Mutation};
use crate::identity::AttributeId;
use crate::values::is_equal_approx;

/// One attribute of the plan.
#[derive(Clone, Copy, Debug)]
pub(super) struct Row {
    slot: usize,
    limit: Option<usize>,
    rank: usize,
    old_base: f64,
    old_current: f64,
    base: f64,
    current: f64,
    write: Option<BaseWrite>,
}

impl Row {
    fn base_moved(&self) -> bool {
        !is_equal_approx(self.base, self.old_base)
    }

    fn requested(&self) -> f64 {
        self.write.map_or(self.old_base, |write| write.requested)
    }
}

impl Attributes {
    /// Settle every attribute as if `proposed` were written. False when the
    /// writes are stale, a bound cannot be followed or a value is refused.
    pub(super) fn plan(&mut self, proposed: &[BaseWrite]) -> bool {
        let mut rows = std::mem::take(&mut self.rows);
        let mut order = std::mem::take(&mut self.order);
        let settled = self.settle(&mut rows, &mut order, proposed);
        self.rows = rows;
        self.order = order;
        settled
    }

    fn settle(&self, rows: &mut Vec<Row>, order: &mut Vec<usize>, proposed: &[BaseWrite]) -> bool {
        rows.clear();
        for (index, slot) in self.slots.iter().enumerate() {
            if self.position(slot.id) == Some(index) {
                rows.push(Row {
                    slot: index,
                    limit: None,
                    rank: 0,
                    old_base: slot.base,
                    old_current: slot.current,
                    base: slot.base,
                    current: slot.current,
                    write: None,
                });
            }
        }
        let row_of = |rows: &[Row], id: AttributeId| {
            rows.iter()
                .position(|row| self.slots.get(row.slot).is_some_and(|slot| slot.id == id))
        };
        for write in proposed {
            let Some(row) = row_of(rows, write.id).and_then(|index| rows.get_mut(index)) else {
                return false;
            };
            if row.write.is_some() || !self.still_matches(write) {
                return false;
            }
            row.write = Some(*write);
            row.base = write.committed;
        }
        for &(held, limit) in &self.bounds {
            if self.is_ambiguous(held) || self.is_ambiguous(limit) {
                return false;
            }
            let (Some(held), Some(limit)) = (row_of(rows, held), row_of(rows, limit)) else {
                return false;
            };
            if let Some(row) = rows.get_mut(held) {
                row.limit = Some(limit);
            }
        }
        rank(rows)
            && self.order_rows(rows, order)
            && order.iter().all(|&index| self.settle_row(rows, index))
    }

    fn order_rows(&self, rows: &[Row], order: &mut Vec<usize>) -> bool {
        order.clear();
        order.extend(0..rows.len());
        order.sort_unstable_by_key(|&index| (rows.get(index).map(|row| row.rank), index));
        true
    }

    fn settle_row(&self, rows: &mut [Row], index: usize) -> bool {
        let Some(mut row) = rows.get(index).copied() else {
            return false;
        };
        let ceiling = row
            .limit
            .and_then(|limit| rows.get(limit))
            .map(|limit| limit.current);
        if let Some(ceiling) = ceiling {
            row.base = row.base.min(ceiling);
        }
        if !row.base.is_finite() {
            return false;
        }
        let Ok(made) = self.evaluate_over(row.slot, row.base, &[], None) else {
            return false;
        };
        row.current = ceiling.map_or(made.value, |ceiling| made.value.min(ceiling));
        if let Some(held) = rows.get_mut(index) {
            *held = row;
        }
        row.current.is_finite()
    }

    /// The base writes the plan asks for, in its order.
    pub(super) fn take_planned_writes(&mut self) -> Vec<BaseWrite> {
        let mut writes = std::mem::take(&mut self.writes);
        writes.clear();
        for row in self.order.iter().filter_map(|&index| self.rows.get(index)) {
            let Some(slot) = self.slots.get(row.slot) else {
                continue;
            };
            if row.write.is_some() || row.base_moved() {
                writes.push(BaseWrite {
                    id: slot.id,
                    storage: slot.storage,
                    revision: slot.base_revision,
                    old_base: row.old_base,
                    requested: row.requested(),
                    committed: row.base,
                });
            }
        }
        writes
    }

    pub(super) fn recompose_bounded(
        &mut self,
        provisional: bool,
        mut report: impl FnMut(AttributeId, Result<Mutation, AttributeError>),
    ) -> Result<(), AttributeError> {
        if !self.plan(&[]) {
            return Err(AttributeError::InvalidOperation);
        }
        if !provisional {
            let planned = self.take_planned_writes();
            let committed = self.commit_prepared(&planned);
            self.writes = planned;
            if !committed {
                return Err(AttributeError::InvalidOperation);
            }
        }
        for row in &mut self.rows {
            let Some(slot) = self.slots.get_mut(row.slot) else {
                continue;
            };
            if slot.replicated {
                row.current = row.old_current;
            } else if !is_equal_approx(row.old_current, row.current) {
                slot.write_current(row.current);
            }
        }
        for row in self.order.iter().filter_map(|&index| self.rows.get(index)) {
            let Some(id) = self.slots.get(row.slot).map(|slot| slot.id) else {
                continue;
            };
            let base_changed = !provisional && row.base_moved();
            let current_changed = !is_equal_approx(row.old_current, row.current);
            if !base_changed && !current_changed {
                continue;
            }
            let mut made = Mutation::unchanged(id, row.old_base, row.old_current);
            made.requested_base = row.requested();
            made.new_base = if provisional { row.old_base } else { row.base };
            made.new_current = row.current;
            made.base_changed = base_changed;
            made.current_changed = current_changed;
            made.was_clamped = !is_equal_approx(made.requested_base, row.base);
            report(id, Ok(made));
        }
        Ok(())
    }
}

/// How late each row is settled: after its limit, and after the rows before it.
/// False when the limits form a circle.
fn rank(rows: &mut [Row]) -> bool {
    for index in 0..rows.len() {
        let (mut child, mut rank, mut steps) = (index, 0, 0);
        while let Some(limit) = rows.get(child).and_then(|row| row.limit) {
            rank += usize::from(child < limit);
            child = limit;
            steps += 1;
            if steps > rows.len() {
                return false;
            }
        }
        if let Some(row) = rows.get_mut(index) {
            row.rank = rank;
        }
    }
    true
}
