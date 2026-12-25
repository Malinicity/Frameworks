//! What a tree reads of its actor beyond the gameplay world, so that a host can
//! refuse to run it with nothing to read it from.

use super::{Derived, TreeCode};

/// The systems of its actor a tree reads, by its conditions or its variables.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Reads {
    /// How many of an item the actor holds.
    pub items: bool,
    /// Where a quest of the actor stands.
    pub quests: bool,
}

impl Reads {
    /// What the conditions of `code` ask and its variables are.
    #[must_use]
    pub fn of(code: &dyn TreeCode) -> Self {
        let asked = code.conditions_read();
        let mut variables = code.derived().iter();
        let counted = variables.any(|held| matches!(held.1, Derived::Items(_)));
        Self {
            items: asked.items || counted,
            quests: asked.quests,
        }
    }
}
