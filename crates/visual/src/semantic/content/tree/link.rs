//! A state that runs another tree as its only child, and which of that tree's
//! variables stand for ours.

use super::variables::closed_up;
use crate::graph::SymbolId;

/// The tree a state runs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TreeLink {
    pub tree: SymbolId,
    /// Variables of that tree that are one of ours instead of its own, by name:
    /// what it is given and what it hands back.
    pub uses: Vec<TreeUse>,
}

/// One variable of a linked tree that is ours.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TreeUse {
    pub variable: Box<str>,
    pub of: u16,
}

impl TreeLink {
    pub fn new(tree: SymbolId) -> Self {
        Self {
            tree,
            uses: Vec::new(),
        }
    }

    /// Ours that stands for the linked variable `name`, when one does.
    pub fn of(&self, name: &str) -> Option<u16> {
        let mut uses = self.uses.iter();
        let found = uses.find(|held| &*held.variable == name);
        found.map(|held| held.of)
    }

    /// Make the linked variable `name` ours at `of`, or its own again.
    pub fn bind(&mut self, name: &str, of: Option<u16>) {
        self.uses.retain(|held| &*held.variable != name);
        if let Some(of) = of {
            self.uses.push(TreeUse {
                variable: name.into(),
                of,
            });
        }
    }

    /// Follow our variables once the one at `gone` is taken out.
    pub(super) fn close_up(&mut self, gone: usize) {
        for held in &mut self.uses {
            held.of = closed_up(held.of, gone);
        }
    }
}
