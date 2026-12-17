//! The connections arriving at one node, keyed by the input they reach.
//!
//! Keying by pin keeps a link attached to its port when a signature reorders
//! its parameters. Two links fit inline, which covers every catalog node, so
//! connecting and undoing there allocates nothing.

use super::Pin;
use super::node::Incoming;

#[derive(Debug, Default, Eq, PartialEq)]
pub(super) struct Incomings {
    inline: [Option<(Pin, Incoming)>; 2],
    spill: Vec<(Pin, Incoming)>,
}

impl Incomings {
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
