//! The connections a node owns, one per pin.
//!
//! A data input is fed by at most one output, and an execution output leads to
//! at most one input, so every connection has exactly one owner: the data input
//! it arrives at, or the execution output it leaves from. Any number of
//! execution outputs may therefore lead to the same input while each slot still
//! holds a single connection.
//!
//! Keying by pin keeps a connection attached to its port when a signature
//! reorders its parameters. A node owns room for every slot it can ever present
//! from the moment it is created, so connecting, replacing and replaying
//! history never grow it.

use super::{
    EdgeId, Endpoint, Flow, GraphError, Kind, Link, MAX_PARAMETERS, MAX_PORTS, NodeId, Pin,
    ValueType,
};

/// Enough for every catalog node without a second allocation.
const INLINE: usize = 3;

/// How many slots a node of `kind` may ever hold, whatever signature its
/// declaration takes later.
pub(super) const fn widest(kind: Kind) -> usize {
    match kind {
        // Calls, entries and returns are those of a function, of either width.
        Kind::Call(_) | Kind::Parent(_) | Kind::Emit(_) | Kind::Send(..) | Kind::Gather(..) => {
            MAX_PARAMETERS + 2
        }
        Kind::Several(several) => several.count() as usize + 1,
        Kind::Await(_) => MAX_PORTS + 6,
        Kind::Listen(_) => 4,
        Kind::Return(_) | Kind::Outputs(_) => MAX_PARAMETERS + 1,
        Kind::Make(_) => crate::semantic::MAX_FIELDS + 1,
        Kind::Unknown(_) | Kind::Expand(_) => MAX_PARAMETERS * 2,
        Kind::Inputs(_) => MAX_PARAMETERS,
        Kind::Switch(_) => crate::semantic::MAX_CASES + 1,
        Kind::Collection(..) => 4,
        Kind::Flow(Flow::Match(_, count)) => 2 * count as usize + 3,
        Kind::Flow(Flow::Sequence(count)) => count as usize + 1,
        Kind::Flow(Flow::Multi(count)) => count as usize + 6,
        Kind::Flow(_) => 8,
        Kind::Refer(_) => 5,
        Kind::Timeline(_) => crate::semantic::MAX_TRACKS + 12,
        Kind::Service(service, _) => service.takes().len() + 5,
        Kind::Compose(of) | Kind::Decompose(of) => of.components().len() + 1,
        _ => INLINE,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Side {
    Input,
    Output,
}

/// Where one connection is kept.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Slot {
    pub node: NodeId,
    pub side: Side,
    pub pin: Pin,
}

/// What a slot holds: the connection and the end of it that is not the slot.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Held {
    pub id: EdgeId,
    pub far: Endpoint,
}

impl Slot {
    pub const fn input(at: Endpoint) -> Self {
        Self {
            node: at.node,
            side: Side::Input,
            pin: at.pin,
        }
    }

    pub const fn output(at: Endpoint) -> Self {
        Self {
            node: at.node,
            side: Side::Output,
            pin: at.pin,
        }
    }

    /// Where a connection of type `ty` from `from` to `to` is kept, and its
    /// other end.
    pub fn of(from: Endpoint, to: Endpoint, ty: ValueType) -> (Self, Endpoint) {
        if ty == ValueType::Execution {
            (Self::output(from), to)
        } else {
            (Self::input(to), from)
        }
    }

    pub const fn endpoint(self) -> Endpoint {
        Endpoint {
            node: self.node,
            pin: self.pin,
        }
    }

    /// The connection this slot describes while it holds `held`.
    pub const fn link(self, held: Held) -> Link {
        let own = self.endpoint();
        match self.side {
            Side::Input => Link {
                id: held.id,
                from: held.far,
                to: own,
            },
            Side::Output => Link {
                id: held.id,
                from: own,
                to: held.far,
            },
        }
    }
}

type Entry = (Side, Pin, Held);

#[derive(Debug, Default, Eq, PartialEq)]
pub(super) struct Slots {
    inline: [Option<Entry>; INLINE],
    spill: Vec<Entry>,
}

impl Slots {
    /// Room for `count` slots held at once.
    pub fn reserved(count: usize) -> Result<Self, GraphError> {
        let mut spill = Vec::new();
        spill
            .try_reserve_exact(count.saturating_sub(INLINE))
            .map_err(|_| GraphError::Capacity)?;
        Ok(Self {
            inline: [None; INLINE],
            spill,
        })
    }

    pub fn len(&self) -> usize {
        self.inline.iter().flatten().count() + self.spill.len()
    }

    pub fn get(&self, side: Side, pin: Pin) -> Option<Held> {
        self.iter()
            .find(|(s, p, _)| *s == side && *p == pin)
            .map(|(_, _, held)| held)
    }

    pub fn iter(&self) -> impl Iterator<Item = Entry> + '_ {
        self.inline.iter().flatten().chain(&self.spill).copied()
    }

    /// Exchange what the slot of `pin` on `side` holds with `other`.
    pub fn swap(&mut self, side: Side, pin: Pin, other: &mut Option<Held>) {
        let matches = |entry: &Entry| entry.0 == side && entry.1 == pin;
        let held = self
            .inline
            .iter_mut()
            .find(|slot| slot.as_ref().is_some_and(matches));
        let previous = if let Some(slot) = held {
            slot.take().map(|(_, _, held)| held)
        } else if let Some(index) = self.spill.iter().position(matches) {
            Some(self.spill.swap_remove(index).2)
        } else {
            None
        };
        if let Some(held) = other.take() {
            match self.inline.iter_mut().find(|slot| slot.is_none()) {
                Some(free) => *free = Some((side, pin, held)),
                None => self.spill.push((side, pin, held)),
            }
        }
        *other = previous;
    }
}
