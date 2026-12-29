//! A tree whose rules jump into the states of a group that asks for a tag.

use super::{rule, state};
use visual::graph::SymbolId;
use visual::semantic::{RulePriority, StateTree, TreeLink, TreeRule, TreeState, TreeWhen};

fn on(event: &str) -> TreeWhen {
    TreeWhen::Event(event.into())
}

/// Outside; inside, for whoever is invited, a porch and a hall. One rule jumps
/// from outside straight into the hall, another goes through the group.
pub fn gate() -> StateTree {
    use RulePriority::Normal;
    let mut outside = state("Outside", Some(0));
    outside.rules.push(rule(on("Step"), 4, Normal));
    outside.rules.push(rule(on("Knock"), 2, Normal));
    let inside = TreeState {
        requires: vec!["Is.Invited".into()],
        ..state("Inside", Some(0))
    };
    let mut porch = state("Porch", Some(2));
    porch.rules.push(rule(on("Step"), 4, Normal));
    let mut hall = state("Hall", Some(2));
    // Back to the root of this tree, which is entered again.
    hall.rules.push(TreeRule {
        reselect: true,
        ..rule(on("Reset"), 0, Normal)
    });
    StateTree {
        states: vec![state("Gate", None), outside, inside, porch, hall],
        ..StateTree::default()
    }
}

/// Runs the gate inside a state that asks for a tag of its own.
pub fn party(gate: SymbolId) -> StateTree {
    let room = TreeState {
        requires: vec!["Is.Dressed".into()],
        runs: Some(TreeLink::new(gate)),
        ..state("Room", Some(0))
    };
    StateTree {
        states: vec![state("Party", None), room],
        ..StateTree::default()
    }
}
