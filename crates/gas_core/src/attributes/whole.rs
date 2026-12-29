//! Whole-number balances, as money is: a base value moved by an exact amount.
//!
//! An ordinary write ignores a change that is small beside the value, as the engine
//! compares floats, and would lose a price of one on a large balance.

use super::{AttributeError, Attributes, BaseWrite, Mutation};
use crate::identity::AttributeId;

/// The largest whole number a 64-bit float holds with every one below it.
pub const MAX_WHOLE: i64 = (1 << 53) - 1;

/// Why a balance was left as it was.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WholeRefusal {
    /// The entity has no such attribute, or more than one set declares it, or it is meta.
    NoAttribute,
    /// The base value is not a whole number from 0 to [`MAX_WHOLE`].
    NotWhole,
    /// The balance would go below zero.
    Insufficient,
    /// The balance would pass [`MAX_WHOLE`].
    Overflow,
    /// A rule of the set or a declared limit would keep another value.
    Limited,
}

/// The whole number a value is, if it is one a balance may hold.
fn whole(value: f64) -> Option<i64> {
    let held = value.fract() == 0.0 && (0.0..=MAX_WHOLE as f64).contains(&value);
    held.then_some(value as i64)
}

impl Attributes {
    /// The lowest declared limit of `id`.
    fn ceiling(&self, id: AttributeId) -> Option<f64> {
        let limits = self.bounds.iter().filter(|(held, _)| *held == id);
        limits
            .filter_map(|(_, limit)| self.current(*limit))
            .reduce(f64::min)
    }

    /// The write that moves the base of `id` by `delta`, changing nothing.
    pub fn stage_whole(&self, id: AttributeId, delta: i64) -> Result<BaseWrite, WholeRefusal> {
        if self.is_ambiguous(id) || self.is_meta(id) {
            return Err(WholeRefusal::NoAttribute);
        }
        let base = self.base(id).ok_or(WholeRefusal::NoAttribute)?;
        let held = whole(base).ok_or(WholeRefusal::NotWhole)?;
        let next = held.checked_add(delta).ok_or(WholeRefusal::Overflow)?;
        if next < 0 {
            return Err(WholeRefusal::Insufficient);
        }
        if next > MAX_WHOLE {
            return Err(WholeRefusal::Overflow);
        }
        let wanted = next as f64;
        let write = self
            .stage_base_write(id, wanted)
            .map_err(|_| WholeRefusal::NoAttribute)?;
        let limited = self.ceiling(id).is_some_and(|ceiling| wanted > ceiling);
        if write.committed != wanted || limited {
            return Err(WholeRefusal::Limited);
        }
        Ok(write)
    }

    /// Writes a staged balance, base and current, however small the change.
    /// Nothing is written when it answers an error.
    pub(crate) fn commit_whole(&mut self, write: &BaseWrite) -> Result<Mutation, AttributeError> {
        if !self.still_matches(write) {
            return Err(AttributeError::Stale);
        }
        let index = self.position(write.id).ok_or(AttributeError::NotFound)?;
        let value = self.evaluate_over(index, write.committed, &[], None)?.value;
        let current = self
            .ceiling(write.id)
            .map_or(value, |ceiling| value.min(ceiling));
        let slot = self.slot_mut(write.id).ok_or(AttributeError::NotFound)?;
        let mut made = Mutation::unchanged(write.id, slot.base, slot.current);
        made.requested_base = write.requested;
        made.new_base = write.committed;
        made.base_changed = slot.base != write.committed;
        made.new_current = current;
        made.current_changed = slot.current != current;
        slot.write_base(write.committed);
        slot.write_current(current);
        Ok(made)
    }
}
