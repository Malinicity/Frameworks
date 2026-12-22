//! The events that wait to be examined, in storage of their own.

use crate::MAX_EVENTS;
use core::error::Error;
use core::fmt;

/// Why an event was not accepted. It is handed back: the sender still has it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PostError<E> {
    /// The instance is not running.
    Stopped(E),
    /// As many events wait as can.
    Full(E),
}

impl<E> fmt::Display for PostError<E> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::Stopped(_) => "the instance is not running",
            Self::Full(_) => "no more events can wait",
        })
    }
}

impl<E: fmt::Debug> Error for PostError<E> {}

/// The waiting events, oldest first. Iterating takes them.
#[derive(Debug)]
pub struct Events<E> {
    slots: [Option<E>; MAX_EVENTS],
    head: usize,
    len: usize,
}

impl<E: Copy> Default for Events<E> {
    fn default() -> Self {
        Self {
            slots: [None; MAX_EVENTS],
            head: 0,
            len: 0,
        }
    }
}

impl<E: Copy> Events<E> {
    /// Queue `event`, or hand it back when there is no room.
    pub(crate) fn push(&mut self, event: E) -> Result<(), E> {
        let at = (self.head + self.len) % MAX_EVENTS;
        match self.slots.get_mut(at) {
            Some(slot) if self.len < MAX_EVENTS => {
                *slot = Some(event);
                self.len += 1;
                Ok(())
            }
            _ => Err(event),
        }
    }

    /// The waiting events, oldest first, left where they are.
    pub(crate) fn waiting(&self) -> impl Iterator<Item = E> + '_ {
        let places = (0..self.len).map(|at| (self.head + at) % MAX_EVENTS);
        places.filter_map(|at| self.slots.get(at).copied().flatten())
    }

    /// The oldest waiting event, left where it is.
    pub(crate) fn front(&self) -> Option<E> {
        self.slots.get(self.head).copied().flatten()
    }
}

impl<E: Copy> Iterator for Events<E> {
    type Item = E;

    fn next(&mut self) -> Option<E> {
        let event = self.slots.get_mut(self.head)?.take()?;
        self.head = (self.head + 1) % MAX_EVENTS;
        self.len -= 1;
        Some(event)
    }
}
