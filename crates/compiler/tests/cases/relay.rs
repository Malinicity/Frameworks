//! Rules that are followed at once: a state that only sends on.

use super::*;

/// A door: a knock is sorted and answered in the same tick.
pub(crate) fn door() -> StateTree {
    use RulePriority::Normal;
    let mut tree = StateTree {
        states: vec![
            state("Door", None),
            state("Shut", Some(0)),
            state("Sorting", Some(0)),
            state("Open", Some(0)),
            state("Refused", Some(0)),
        ],
        ..StateTree::default()
    };
    if let Some(shut) = tree.states.get_mut(1) {
        let knock = TreeWhen::Event("Knock".into());
        shut.rules.push(rule(knock, 2, Normal));
    }
    if let Some(sorting) = tree.states.get_mut(2) {
        sorting.rules.push(rule(TreeWhen::Now, 3, Normal));
        sorting.rules.push(rule(TreeWhen::Now, 4, Normal));
    }
    if let Some(open) = tree.states.get_mut(3) {
        open.requires = vec!["Has.Key".into()];
    }
    tree
}

/// Two states that send to each other, the second asking `requires` of the
/// actor before it can be entered.
fn round(requires: &str) -> StateTree {
    use RulePriority::Normal;
    let mut tree = StateTree {
        states: vec![
            state("Round", None),
            state("Here", Some(0)),
            state("There", Some(0)),
        ],
        ..StateTree::default()
    };
    if let Some(here) = tree.states.get_mut(1) {
        here.rules.push(rule(TreeWhen::Now, 2, Normal));
    }
    if let Some(there) = tree.states.get_mut(2) {
        let asked = Some(requires).filter(|tag| !tag.is_empty());
        there.requires = asked.into_iter().map(Box::from).collect();
        there.rules.push(rule(TreeWhen::Now, 1, Normal));
    }
    tree
}

#[test]
fn rules_at_once_that_can_never_stop_are_refused() {
    let refused = compiler::content(&symbols(vec![("Round", round(""))]));
    assert_eq!(
        refused,
        Err("Rules that fire at once go round without ever stopping.")
    );
    assert!(compiler::content(&symbols(vec![("Round", round("Has.Key"))])).is_ok());
}
