//! Further conditions of a state: a variable compared with a number or with a
//! table cell, joined to the ones before it.

use super::{StateTree, TreeTask, TreeWhen};
use crate::graph::Float;
use crate::semantic::content::CellRef;

pub const MAX_STATE_COMPARES: usize = 8;
const COMPARES: [(Compare, &str); 6] = [
    (Compare::AtLeast, "ge"),
    (Compare::More, "gt"),
    (Compare::AtMost, "le"),
    (Compare::Less, "lt"),
    (Compare::Equal, "eq"),
    (Compare::Different, "ne"),
];

/// How a variable is compared; a variable that reads nothing fails every one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Compare {
    AtLeast,
    More,
    AtMost,
    Less,
    Equal,
    Different,
}

impl Compare {
    #[must_use]
    pub fn word(self) -> &'static str {
        let found = COMPARES.iter().find(|(held, _)| *held == self);
        found.map_or("ge", |(_, word)| word)
    }

    #[must_use]
    pub fn of(word: &str) -> Option<Self> {
        let found = COMPARES.iter().find(|(_, held)| *held == word);
        found.map(|(held, _)| *held)
    }
}

/// A number written in place, the cell it is read from, or the variable that
/// holds it while the tree runs, which only a condition compares with.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Amount {
    Fixed(Float),
    Cell(CellRef),
    Variable(u16),
}

/// Conditions are folded in their order, the first of them after `needs`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TreeCompare {
    /// Whether it is enough instead of one more thing that must hold.
    pub or: bool,
    pub variable: u16,
    pub op: Compare,
    pub value: Amount,
}

impl StateTree {
    /// Whether it says what only schema 23 can hold.
    #[must_use]
    pub fn binds_cells(&self) -> bool {
        self.states.iter().any(|state| {
            let wait = |task: &TreeTask| match task {
                // Schema 27 holds a wait that varies, so cells or not.
                TreeTask::WaitFor(_) | TreeTask::WaitAbout(..) => true,
                TreeTask::Game(game) => !game.values.is_empty(),
                TreeTask::Watch(watch) => matches!(watch.every, Amount::Cell(_)),
                _ => false,
            };
            let after = state.rules.iter();
            let mut after = after.filter(|rule| matches!(rule.when, TreeWhen::AfterCell(_)));
            !state.compares.is_empty() || state.tasks.iter().any(wait) || after.next().is_some()
        })
    }
}
