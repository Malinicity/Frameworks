//! What the compiler accepts and the author should look at.

use crate::origin::Origin;

/// Something the compiler accepts and the author should look at.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Warning {
    pub id: &'static str,
    pub message: &'static str,
    /// What the author of the member it is about says about it.
    pub note: Option<Box<str>>,
    pub origin: Origin,
}

impl Warning {
    /// What the analysis of a document found that does not stop it.
    pub(crate) fn found(code: visual::authoring::Code, origin: Origin) -> Self {
        Self {
            id: code.id(),
            message: code.message(),
            origin,
            note: None,
        }
    }

    /// A function with more inputs than the engine binding carries.
    pub(crate) fn not_in_engine(origin: Origin) -> Self {
        Self {
            id: "FW0057",
            message: "The engine cannot call this function: it takes more than 14 values, the most it carries. Graphs and Rust still call it.",
            origin,
            note: None,
        }
    }

    /// An operation on constants that faults whenever a side that is not
    /// certain to run does evaluate it.
    pub(crate) fn may_always_fault(origin: Origin) -> Self {
        Self {
            id: "FW0055",
            message: "This operation always faults when it is evaluated: its operands are constants. It runs only if the choice that guards it takes that side.",
            origin,
            note: None,
        }
    }
}
