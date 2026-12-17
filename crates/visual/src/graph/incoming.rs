//! The connections arriving at one node, keyed by the input they reach.
//!
//! Keying by pin keeps a link attached to its port when a signature reorders
//! its parameters. Two links fit inline, which covers every catalog node. A
//! node whose signature can be wider owns room for all of it from the moment
//! it is created, so connecting, replacing and replaying history never grow it.

use super::node::Incoming;
use super::{GraphError, Pin};

const INLINE: usize = 2;

#[derive(Debug, Default, Eq, PartialEq)]
pub(super) struct Incomings {
    inline: [Option<(Pin, Incoming)>; INLINE],
    spill: Vec<(Pin, Incoming)>,
}

impl Incomings {
    /// Room for a connection on each of `inputs` pins at once.
    pub fn reserved(inputs: usize) -> Result<Self, GraphError> {
        let mut spill = Vec::new();
        spill
            .try_reserve_exact(inputs.saturating_sub(INLINE))
            .map_err(|_| GraphError::Capacity)?;
        Ok(Self {
            inline: [None; INLINE],
            spill,
        })
    }

    pub fn len(&self) -> usize {
        self.inline.iter().flatten().count() + self.spill.len()
    }

    pub fn get(&self, pin: Pin) -> Option<Incoming> {
        self.iter()
            .find(|(candidate, _)| *candidate == pin)
            .map(|(_, link)| link)
    }

    pub fn iter(&self) -> impl Iterator<Item = (Pin, Incoming)> + '_ {
        self.inline.iter().flatten().chain(&self.spill).copied()
    }

    /// Exchange what arrives at `pin` with `other`.
    pub fn swap(&mut self, pin: Pin, other: &mut Option<Incoming>) {
        let held = self
            .inline
            .iter_mut()
            .find(|slot| matches!(slot, Some((candidate, _)) if *candidate == pin));
        let previous = if let Some(slot) = held {
            slot.take().map(|(_, link)| link)
        } else if let Some(index) = self
            .spill
            .iter()
            .position(|(candidate, _)| *candidate == pin)
        {
            Some(self.spill.swap_remove(index).1)
        } else {
            None
        };
        if let Some(link) = other.take() {
            match self.inline.iter_mut().find(|slot| slot.is_none()) {
                Some(free) => *free = Some((pin, link)),
                None => self.spill.push((pin, link)),
            }
        }
        *other = previous;
    }
}
