//! Undoing writes, and only those that are still one's own.

use super::{AttributeError, Attributes, BaseWrite, Mutation};
use crate::identity::AttributeId;
use crate::values::is_equal_approx;

/// An attribute as it was before a write.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Receipt {
    id: AttributeId,
    storage: u64,
    base_before: f64,
    current_before: f64,
}

impl Receipt {
    pub(crate) fn base_before(&self) -> f64 {
        self.base_before
    }
}

impl Attributes {
    /// Moves with every write of the base.
    pub(crate) fn base_revision(&self, id: AttributeId) -> Option<u64> {
        self.slot(id).map(|slot| slot.base_revision)
    }

    pub fn receipt(&self, id: AttributeId) -> Option<Receipt> {
        self.slot(id).map(|slot| Receipt {
            id,
            storage: slot.storage,
            base_before: slot.base,
            current_before: slot.current,
        })
    }

    fn holds(&self, receipt: &Receipt) -> bool {
        self.slot(receipt.id)
            .is_some_and(|slot| slot.storage == receipt.storage)
    }

    pub fn restore_base(&mut self, receipt: &Receipt) -> Result<Mutation, AttributeError> {
        if !self.holds(receipt) {
            return Err(AttributeError::NotFound);
        }
        let slot = self.slot(receipt.id).ok_or(AttributeError::NotFound)?;
        let write = BaseWrite {
            id: receipt.id,
            storage: receipt.storage,
            revision: slot.base_revision,
            old_base: slot.base,
            requested: receipt.base_before,
            committed: receipt.base_before,
        };
        self.commit_base_write(&write)
    }

    fn restored(&self, receipt: &Receipt) -> bool {
        self.holds(receipt)
            && self.slot(receipt.id).is_some_and(|slot| {
                is_equal_approx(slot.base, receipt.base_before)
                    && is_equal_approx(slot.current, receipt.current_before)
            })
    }

    /// Put the value back if its base is still `expected`.
    pub fn restore_if_unchanged(
        &mut self,
        receipt: &Receipt,
        expected: f64,
        report: impl FnMut(AttributeId, Result<Mutation, AttributeError>),
    ) -> bool {
        let as_expected = self.holds(receipt)
            && self
                .base(receipt.id)
                .is_some_and(|base| is_equal_approx(base, expected));
        if !as_expected {
            return false;
        }
        let Ok(made) = self.restore_base(receipt) else {
            return false;
        };
        if made.base_changed && self.recompose_all(false, report).is_err() {
            return false;
        }
        self.restored(receipt)
    }
}

#[derive(Debug)]
struct Entry {
    before: Receipt,
    /// The revision our last write left.
    revision: u64,
    conflicted: bool,
    undone: bool,
}

/// The writes of one transaction, so that exactly they can be undone.
#[derive(Debug)]
pub struct WriteJournal {
    /// In the order of the last write to each.
    entries: Vec<Entry>,
    closed: bool,
    failed: bool,
    refused_dependency: bool,
}

impl WriteJournal {
    /// Room for writes to `attributes` different values.
    pub fn with_capacity(attributes: usize) -> Self {
        Self {
            entries: Vec::with_capacity(attributes),
            closed: false,
            failed: false,
            refused_dependency: false,
        }
    }

    /// Empty again, to be lent to another commit; what it holds is dropped, the room is kept.
    pub(crate) fn reset_for_reuse(&mut self) {
        self.entries.clear();
        self.closed = false;
        self.failed = false;
        self.refused_dependency = false;
    }

    pub fn commit_write(&mut self, held: &mut Attributes, write: &BaseWrite) {
        let index = self
            .entries
            .iter()
            .position(|entry| entry.before.id == write.id);
        let full = index.is_none() && self.entries.len() == self.entries.capacity();
        let Some(before) = held.receipt(write.id).filter(|_| !self.closed && !full) else {
            self.failed = true;
            return;
        };
        if let Some(entry) = index.and_then(|index| self.entries.get_mut(index))
            && !owns(entry, held)
        {
            entry.conflicted = true;
            self.failed = true;
            return;
        }
        let Ok(made) = held.commit_base_write(write) else {
            self.failed = true;
            return;
        };
        if !made.base_changed {
            return;
        }
        let Some(revision) = held.slot(write.id).map(|slot| slot.base_revision) else {
            return;
        };
        let mut entry = match index {
            Some(index) => self.entries.remove(index),
            None => Entry {
                before,
                revision,
                conflicted: false,
                undone: false,
            },
        };
        entry.revision = revision;
        self.entries.push(entry);
    }

    pub(super) fn commit_all(&mut self, held: &mut Attributes, writes: &[BaseWrite]) -> bool {
        for write in writes {
            self.commit_write(held, write);
        }
        self.is_valid()
    }

    pub fn is_valid(&self) -> bool {
        !self.closed && !self.failed && !self.refused_dependency
    }

    /// Something depends on a write in a way that cannot be undone here.
    pub fn refuse_dependency(&mut self) {
        self.refused_dependency = true;
    }

    pub fn owns_committed_writes(&self, held: &Attributes) -> bool {
        self.is_valid() && self.entries.iter().all(|entry| owns(entry, held))
    }

    /// Undo what is still ours, newest first. True when all of it was. A
    /// journal settles once.
    pub fn compensate(
        &mut self,
        held: &mut Attributes,
        report: impl FnMut(AttributeId, Result<Mutation, AttributeError>),
    ) -> bool {
        if self.closed {
            return false;
        }
        self.closed = true;
        let mut restored = !self.failed;
        let mut changed = false;
        for entry in self.entries.iter_mut().rev() {
            let made = owns(entry, held).then(|| held.restore_base(&entry.before));
            let Some(Ok(made)) = made else {
                restored = false;
                continue;
            };
            if let Some(slot) = held.slot(entry.before.id) {
                entry.revision = slot.base_revision;
            }
            entry.undone = true;
            changed |= made.base_changed;
        }
        if changed && held.recompose_all(false, report).is_err() {
            restored = false;
        }
        restored
            && self
                .entries
                .iter()
                .filter(|entry| entry.undone)
                .all(|entry| {
                    owns(entry, held)
                        && held
                            .base(entry.before.id)
                            .is_some_and(|base| is_equal_approx(base, entry.before.base_before))
                })
    }

    /// Keep the writes: there is nothing left to undo.
    pub fn release(&mut self) {
        self.closed = true;
        self.entries.clear();
    }

    /// Start another transaction in the same storage.
    pub fn reset(&mut self) {
        self.entries.clear();
        self.closed = false;
        self.failed = false;
        self.refused_dependency = false;
    }
}

fn owns(entry: &Entry, held: &Attributes) -> bool {
    !entry.conflicted
        && held.holds(&entry.before)
        && held
            .slot(entry.before.id)
            .is_some_and(|slot| slot.base_revision == entry.revision)
}
