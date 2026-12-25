//! Where the one network is: closed, here, or out at work. While it is out it
//! still says what it is, and a `close` or an `open` made meanwhile stands when
//! the work gives it back.

use super::Net;
use crate::report::report;
use crate::{WorldUnavailable, with_world};
use gas_core::identity::EntityId;
use gas_core::net::Session;
use std::cell::{Cell, RefCell};

enum Slot {
    Closed,
    Here(Box<Net>),
    /// Taken by the work on the opening it names.
    Out {
        opening: u64,
        authority: bool,
    },
}

#[derive(Clone, Copy)]
pub(super) enum Where {
    Closed,
    Here,
    Out { authority: bool },
}

thread_local! {
    static SLOT: RefCell<Slot> = const { RefCell::new(Slot::Closed) };
    /// The entities the network knew when the work that has it out began.
    static BOUND: RefCell<Vec<EntityId>> = const { RefCell::new(Vec::new()) };
    static OPENINGS: Cell<u64> = const { Cell::new(0) };
}

pub(super) fn whereabouts() -> Where {
    SLOT.with_borrow(|slot| match slot {
        Slot::Closed => Where::Closed,
        Slot::Here(_) => Where::Here,
        Slot::Out { authority, .. } => Where::Out {
            authority: *authority,
        },
    })
}

/// Hold a network just opened. The caller saw that none was open.
pub(super) fn put(mut net: Net) {
    let opening = OPENINGS.get().wrapping_add(1);
    OPENINGS.set(opening);
    net.opening = opening;
    SLOT.set(Slot::Here(Box::new(net)));
}

/// Take the network to work on it. None when closed or out already.
pub(super) fn take() -> Option<Box<Net>> {
    SLOT.with_borrow_mut(|slot| {
        let Slot::Here(net) = slot else {
            return None;
        };
        let out = Slot::Out {
            opening: net.opening,
            authority: net.session.is_authority(),
        };
        match std::mem::replace(slot, out) {
            Slot::Here(net) => Some(net),
            Slot::Closed | Slot::Out { .. } => None,
        }
    })
}

/// Whether the network of `opening`, out at work, is still the one wanted.
pub(super) fn wanted(opening: u64) -> bool {
    SLOT.with_borrow(|slot| matches!(slot, Slot::Out { opening: out, .. } if *out == opening))
}

/// Put back what was taken, unless it was closed meanwhile: then it is let go
/// of here, and one opened since stays. Whether it was put back.
pub(super) fn give_back(net: Box<Net>) -> bool {
    if wanted(net.opening) {
        SLOT.set(Slot::Here(net));
        return true;
    }
    discard(net);
    false
}

/// Forget the network. One out at work is let go of when it comes back.
pub(super) fn close() {
    if let Slot::Here(net) = SLOT.replace(Slot::Closed) {
        discard(net);
    }
}

fn discard(net: Box<Net>) {
    let Net {
        session,
        mut carrier,
        ..
    } = *net;
    carrier.unbind();
    // With no world installed there is nothing the session could have left.
    if with_world(|world| session.close(world)) == Err(WorldUnavailable::Busy) {
        report(&["GAS_Core: the network was closed while the world was at work."]);
    }
}

/// Read or change the network while it is here.
pub(super) fn here<R>(work: impl FnOnce(&mut Net) -> R) -> Option<R> {
    SLOT.with_borrow_mut(|slot| match slot {
        Slot::Here(net) => Some(work(net)),
        Slot::Closed | Slot::Out { .. } => None,
    })
}

/// Before work that may run code of the game. Reuses its room.
pub(super) fn remember(session: &Session) {
    BOUND.with_borrow_mut(|bound| {
        let registry = session.registry();
        bound.clear();
        bound.extend(registry.ids().filter_map(|id| registry.entity(id)));
    });
}

/// Whether `entity` was on the network when the work began.
pub(super) fn knew(entity: EntityId) -> bool {
    BOUND.with_borrow(|bound| bound.contains(&entity))
}
