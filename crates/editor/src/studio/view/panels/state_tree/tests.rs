use super::scope::changed;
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

/// Root, with Combat (Attack and Cover under it) and Idle.
fn fight() -> StateTree {
    let mut tree = StateTree::new();
    for (parent, name) in [(0, "Combat"), (1, "Attack"), (1, "Cover"), (0, "Idle")] {
        tree.states.push(TreeState {
            name: name.into(),
            parent: Some(parent),
            ..TreeState::default()
        });
    }
    tree
}

#[test]
fn a_rule_says_which_states_it_leaves_and_enters() {
    let tree = fight();
    let said = |from: usize, to: u16, reselect: bool| {
        let mut state = TreeState::default();
        state.add_rule();
        let rule = state.rules.first_mut();
        let rule = rule.map(|rule| {
            (rule.to, rule.reselect) = (to, reselect);
            rule.clone()
        });
        rule.and_then(|rule| changed(&tree, from, &rule))
    };
    let told = |from, to, reselect, wanted: &str| {
        assert_eq!(said(from, to, reselect).as_deref(), Some(wanted));
    };
    // Shared ancestors stay.
    told(2, 3, false, "Leaves Attack · enters Cover");
    told(2, 4, false, "Leaves Combat, Attack · enters Idle");
    // What holds others takes them with it, and picks one when entered.
    told(
        1,
        4,
        false,
        "Leaves Combat and what is active under it · enters Idle",
    );
    told(
        4,
        1,
        false,
        "Leaves Idle · enters Combat and what it picks under it",
    );
    // A target that is active is skipped, or left and entered again.
    told(2, 1, false, "Skipped: Combat is active already");
    told(
        2,
        1,
        true,
        "Leaves Combat, Attack · enters Combat and what it picks under it",
    );
    told(2, 2, true, "Leaves Attack · enters Attack");
    // A target under the state of the rule may or may not be active.
    told(
        1,
        3,
        false,
        "Skipped while Cover is active · else leaves what is active under Combat off the way to it · enters Cover",
    );
    told(
        1,
        3,
        true,
        "Leaves what is active under Combat off the way to Cover, and Cover · enters Cover",
    );
    told(
        0,
        3,
        true,
        "Leaves what is active under Root off the way to Cover, and Cover · enters Combat, Cover as far as not active",
    );
    assert_eq!(said(1, REMOVED, false), None);
}
