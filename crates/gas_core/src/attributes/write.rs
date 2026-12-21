//! Writing values: staged first, committed only while still current.

use super::{AttributeError, Attributes, WriteJournal};
use crate::identity::AttributeId;
use crate::values::is_equal_approx;

/// A base value on its way in, tied to the value it was read from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BaseWrite {
    pub(super) id: AttributeId,
    pub(super) storage: u64,
    pub(super) revision: u64,
    pub(super) old_base: f64,
    pub(super) requested: f64,
    pub(super) committed: f64,
}

impl BaseWrite {
    pub fn attribute(&self) -> AttributeId {
        self.id
    }

    pub fn old_base(&self) -> f64 {
        self.old_base
    }

    /// What was asked for.
    pub fn requested(&self) -> f64 {
        self.requested
    }

    /// What the set's rule allows.
    pub fn committed(&self) -> f64 {
        self.committed
    }
}

/// What a write or a recomposition did to one attribute.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mutation {
    pub attribute: AttributeId,
    pub old_base: f64,
    pub requested_base: f64,
    pub new_base: f64,
    pub old_current: f64,
    pub new_current: f64,
    pub base_changed: bool,
    pub current_changed: bool,
    pub was_clamped: bool,
}

impl Mutation {
    pub(super) fn unchanged(attribute: AttributeId, base: f64, current: f64) -> Self {
        Self {
            attribute,
            old_base: base,
            requested_base: base,
            new_base: base,
            old_current: current,
            new_current: current,
            base_changed: false,
            current_changed: false,
            was_clamped: false,
        }
    }
}

impl Attributes {
    pub fn stage_base_write(
        &self,
        id: AttributeId,
        requested: f64,
    ) -> Result<BaseWrite, AttributeError> {
        let slot = self.slot(id).ok_or(AttributeError::NotFound)?;
        let rules = self.rules(slot.set).ok_or(AttributeError::NotFound)?;
        Ok(BaseWrite {
            id,
            storage: slot.storage,
            revision: slot.base_revision,
            old_base: slot.base,
            requested,
            committed: rules.pre_attribute_base_change(id, requested, self),
        })
    }

    pub(super) fn still_matches(&self, write: &BaseWrite) -> bool {
        self.slot(write.id).is_some_and(|slot| {
            slot.storage == write.storage
                && slot.base_revision == write.revision
                && slot.base == write.old_base
        })
    }

    pub fn commit_base_write(&mut self, write: &BaseWrite) -> Result<Mutation, AttributeError> {
        let current = self.still_matches(write);
        let slot = self.slot_mut(write.id).ok_or(AttributeError::NotFound)?;
        if !current {
            return Err(AttributeError::Stale);
        }
        if !write.committed.is_finite() {
            return Err(AttributeError::NonFinite);
        }
        let mut made = Mutation::unchanged(write.id, slot.base, slot.current);
        made.requested_base = write.requested;
        made.was_clamped = !is_equal_approx(write.committed, write.requested);
        if !is_equal_approx(write.committed, slot.base) {
            slot.write_base(write.committed);
            made.new_base = write.committed;
            made.base_changed = true;
        }
        Ok(made)
    }

    /// Commit every write or none of them.
    pub(super) fn commit_prepared(&mut self, writes: &[BaseWrite]) -> bool {
        let sound = writes.iter().enumerate().all(|(seen, write)| {
            write.committed.is_finite()
                && self.still_matches(write)
                && !writes
                    .iter()
                    .take(seen)
                    .any(|earlier| earlier.id == write.id)
        });
        sound
            && writes
                .iter()
                .all(|write| self.commit_base_write(write).is_ok())
    }

    /// Commit a batch of base values, settling declared bounds with it.
    pub fn commit_batch(&mut self, writes: &[BaseWrite]) -> bool {
        if self.bounds.is_empty() || writes.is_empty() {
            return self.commit_prepared(writes);
        }
        if !self.plan(writes) {
            return false;
        }
        let planned = self.take_planned_writes();
        let committed = self.commit_prepared(&planned);
        self.writes = planned;
        committed
    }

    /// `commit_batch` with each write kept in `journal`.
    pub(crate) fn commit_journaled(
        &mut self,
        writes: &[BaseWrite],
        journal: &mut WriteJournal,
    ) -> bool {
        if self.bounds.is_empty() || writes.is_empty() {
            return journal.commit_all(self, writes);
        }
        if !self.plan(writes) {
            return false;
        }
        let planned = self.take_planned_writes();
        let committed = journal.commit_all(self, &planned);
        self.writes = planned;
        committed
    }

    /// Compose one attribute from its base and what stands on it.
    pub fn recompose(&mut self, id: AttributeId) -> Result<Mutation, AttributeError> {
        let index = self.position(id).ok_or(AttributeError::NotFound)?;
        self.recompose_at(index)
    }

    fn recompose_at(&mut self, index: usize) -> Result<Mutation, AttributeError> {
        let slot = *self.slots.get(index).ok_or(AttributeError::NotFound)?;
        let value = self.evaluate_over(index, slot.base, &[], None)?.value;
        let mut made = Mutation::unchanged(slot.id, slot.base, slot.current);
        if !slot.replicated && !is_equal_approx(value, slot.current) {
            if let Some(held) = self.slots.get_mut(index) {
                held.write_current(value);
            }
            made.new_current = value;
            made.current_changed = true;
        }
        Ok(made)
    }

    /// Compose every attribute, reporting those that moved or failed. A
    /// provisional pass leaves base values alone.
    pub fn recompose_all(
        &mut self,
        provisional: bool,
        mut report: impl FnMut(AttributeId, Result<Mutation, AttributeError>),
    ) -> Result<(), AttributeError> {
        if !self.bounds.is_empty() {
            return self.recompose_bounded(provisional, report);
        }
        for index in 0..self.slots.len() {
            let Some(id) = self.slots.get(index).map(|slot| slot.id) else {
                continue;
            };
            if self.position(id) != Some(index) {
                continue;
            }
            match self.recompose_at(index) {
                Ok(made) if !made.current_changed => {}
                outcome => report(id, outcome),
            }
        }
        Ok(())
    }

    /// Run every base through its rule once and compose everything.
    pub fn initialize(
        &mut self,
        report: impl FnMut(AttributeId, Result<Mutation, AttributeError>),
    ) -> Result<(), AttributeError> {
        let mut writes = std::mem::take(&mut self.writes);
        writes.clear();
        writes.extend(self.slots.iter().enumerate().filter_map(|(index, slot)| {
            if self.position(slot.id) != Some(index) {
                return None;
            }
            self.stage_base_write(slot.id, slot.base).ok()
        }));
        let refused = writes
            .iter()
            .filter(|write| self.commit_base_write(write).is_err())
            .count();
        self.writes = writes;
        for slot in &mut self.slots {
            let base = slot.base;
            slot.write_current(base);
        }
        self.recompose_all(false, report)?;
        if refused == 0 {
            Ok(())
        } else {
            Err(AttributeError::NonFinite)
        }
    }

    /// Take the values an authority sent. A base without a current value is
    /// composed here.
    pub fn apply_replicated(
        &mut self,
        id: AttributeId,
        base: Option<f64>,
        current: Option<f64>,
    ) -> Result<Mutation, AttributeError> {
        let before = self.current(id).ok_or(AttributeError::NotFound)?;
        if base
            .into_iter()
            .chain(current)
            .any(|value| !value.is_finite())
        {
            return Err(AttributeError::NonFinite);
        }
        let write = base
            .map(|value| self.stage_base_write(id, value))
            .transpose()?;
        let current = match (&write, current) {
            (Some(write), None) => Some(self.evaluate(id, Some(write), &[], None)?.value),
            _ => current,
        };
        let mut made = match &write {
            Some(write) => self.commit_base_write(write)?,
            None => {
                let held = self.base(id).ok_or(AttributeError::NotFound)?;
                Mutation::unchanged(id, held, before)
            }
        };
        let slot = self.slot_mut(id).ok_or(AttributeError::NotFound)?;
        if let Some(value) = current {
            // Retires whatever was predicted from the old value.
            slot.base_revision += 1;
            slot.write_current(value);
            slot.replicated = true;
        }
        made.old_current = before;
        made.new_current = slot.current;
        made.current_changed = !is_equal_approx(before, slot.current);
        Ok(made)
    }

    /// Empty a meta attribute once its execution has read it.
    pub fn clear_meta(&mut self, id: AttributeId) {
        if let Some(slot) = self.slot_mut(id).filter(|slot| slot.meta) {
            slot.write_base(0.0);
            slot.write_current(0.0);
        }
    }
}
