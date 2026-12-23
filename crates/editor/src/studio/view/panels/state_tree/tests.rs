use super::variables::{offered, variable_now};
use super::{Named, outline_name, target_now};
use visual::graph::SymbolId;
use visual::semantic::{REMOVED, StateTree, TreeState};

fn shown(held: Option<Named>) -> Option<String> {
    held.map(|held| held.to_string())
}

#[test]
fn a_rule_to_a_removed_state_says_so() {
    let root = Named {
        at: 0,
        id: SymbolId::new(0),
        name: "Root".into(),
    };
    let targets = [root];
    assert_eq!(shown(target_now(&targets, 0)).as_deref(), Some("Root"));
    let lost = shown(target_now(&targets, REMOVED));
    assert_eq!(lost.as_deref(), Some("Removed state"));
}

#[test]
fn a_removed_variable_is_not_read_as_none() {
    let tree = StateTree::new();
    let choices = offered(&tree, true, |_| true);
    let none = shown(variable_now(&choices, None));
    assert_eq!(none.as_deref(), Some("none"));
    let lost = shown(variable_now(&choices, Some(REMOVED)));
    assert_eq!(lost.as_deref(), Some("Removed variable"));
}

#[test]
fn a_state_with_a_broken_reference_is_marked_in_the_outline() {
    let mut state = TreeState {
        name: "Idle".into(),
        ..TreeState::default()
    };
    assert_eq!(outline_name(&state), "Idle");
    state.breakpoint = true;
    state.add_rule();
    for rule in &mut state.rules {
        rule.to = REMOVED;
    }
    assert_eq!(outline_name(&state), "● ! Idle");
}
