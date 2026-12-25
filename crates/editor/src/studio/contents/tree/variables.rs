//! The variables of the open tree and the score that reads one.

use super::{Msg, Typed};
use crate::studio::Studio;
use visual::semantic::StateTree;

impl Studio {
    /// A variable score starts from the first number variable there is.
    pub(super) fn pick_score(&mut self, word: &'static str) {
        let held = self.content().and_then(|held| held.state_tree());
        let first = held.and_then(|tree| {
            let mut variables = (0u16..).zip(&tree.variables);
            variables.find(|(_, held)| held.start.is_number() && !held.start.is_read())
        });
        let Some(first) = first
            .map(|(at, _)| at)
            .or((word != "variable").then_some(0))
        else {
            self.status = "The tree has no number variable to score by";
            return;
        };
        self.contents.tree.typed = None;
        self.alter_state("State changed", |state| state.pick_score(word, first));
    }

    pub(super) fn variable_message(&mut self, message: Msg) {
        match message {
            Msg::AddVariable => {
                self.alter_tree("Variable added", |tree| {
                    let added = tree.add_variable("number");
                    added.map(|_| ()).ok_or("A tree holds at most 32 variables")
                });
            }
            Msg::RemoveVariable(at) => {
                self.contents.tree.typed = None;
                self.alter_tree("Variable deleted · Ctrl+Z restores it", |tree| {
                    tree.remove_variable(at)
                        .then_some(())
                        .ok_or("That variable is gone")
                });
            }
            Msg::PickKind(at, word) => {
                self.contents.tree.typed = None;
                self.alter_tree("Variable changed", |tree| tree.pick_kind(at, word));
            }
            Msg::TypeVariable(at, part, text) => {
                self.contents.tree.typed = Some((Typed::Variable(at, part), text));
            }
            Msg::PickSource(at, part, row) => {
                self.contents.tree.typed = None;
                let text = row.to_string();
                self.alter_tree("Variable changed", |tree| {
                    tree.set_variable(at, part, &text)
                });
            }
            Msg::CommitVariable(at, part) => {
                let typed = self.contents.tree.typed.take();
                let wanted = Typed::Variable(at, part);
                let Some((_, text)) = typed.filter(|(held, _)| *held == wanted) else {
                    return;
                };
                let change = |tree: &mut StateTree| tree.set_variable(at, part, &text);
                if !self.alter_tree("Variable changed", change) {
                    self.contents.tree.typed = Some((wanted, text));
                }
            }
            _ => {}
        }
    }
}
