//! What only the mutable world can answer, asked before conditions read it:
//! whether the actor could activate an ability now. The answer is good for one
//! observation, and activating still goes through the gate.

use super::value::MAX_VARIABLES;
use super::{Actor, Derived};

/// Bits by variable place: whether there was a grant to ask about, and what the
/// gate said.
#[derive(Clone, Copy, Debug, Default)]
pub struct Observed {
    known: u32,
    ready: u32,
}

const _: () = assert!(MAX_VARIABLES <= u32::BITS as usize);

impl Observed {
    fn set(&mut self, at: u16, ready: Option<bool>) {
        let Some(bit) = 1u32.checked_shl(u32::from(at)) else {
            return;
        };
        self.known &= !bit;
        self.ready &= !bit;
        if let Some(ready) = ready {
            self.known |= bit;
            self.ready |= if ready { bit } else { 0 };
        }
    }

    /// One when the gate would let it, zero when not, and not a number when
    /// there is no grant to ask about.
    pub(super) fn value(self, at: usize) -> f64 {
        let bit = u32::try_from(at).ok().and_then(|at| 1u32.checked_shl(at));
        match bit {
            Some(bit) if self.known & bit != 0 => f64::from(u8::from(self.ready & bit != 0)),
            _ => f64::NAN,
        }
    }
}

/// Ask the gate about every ability `derived` names.
pub(super) fn observe(derived: &[(u16, Derived)], actor: &mut Actor<'_>) {
    for (at, source) in derived {
        let Derived::Ready(key) = *source else {
            continue;
        };
        let ready = ready(actor, key);
        actor.observed.set(*at, ready);
    }
}

fn ready(actor: &mut Actor<'_>, key: u32) -> Option<bool> {
    let owner = actor.owner?;
    let definition = actor.holdings?.ability(key)?;
    // A grant that is not there, or that is there twice, is not guessed at.
    let handle = actor.gas.unique_grant(owner, &definition)?;
    Some(actor.gas.can_activate(handle).is_ok())
}
