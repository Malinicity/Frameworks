//! Rules that are followed at once: a state that only sends on.

use super::*;
use visual::semantic::{TreePick, TreeScore, TreeValue, TreeVariable};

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

fn compiled(tree: StateTree) -> Result<(), &'static str> {
    compiler::content(&symbols(vec![("Round", tree)])).map(drop)
}

const ROUND: Result<(), &str> = Err("Rules that fire at once go round without ever stopping.");

#[test]
fn rules_at_once_that_can_never_stop_are_refused() {
    assert_eq!(compiled(round("")), ROUND);
    assert_eq!(compiled(round("Has.Key")), Ok(()));
}

#[test]
fn a_value_that_a_state_needs_can_stop_a_round_at_once() -> Outcome {
    let mut tree = round("");
    tree.variables = vec![TreeVariable {
        id: 0,
        name: "flag".into(),
        start: TreeValue::Flag(false),
    }];
    if let Some(there) = tree.states.get_mut(2) {
        there.needs = Some(TreeNeed {
            variable: 0,
            at_least: seconds(1.0)?,
        });
    }
    assert_eq!(compiled(tree), Ok(()));
    Ok(())
}

#[test]
fn a_round_that_every_fallback_keeps_going_is_refused() {
    let mut tree = round("Has.Key");
    tree.states.push(state("Other", Some(0)));
    let back = rule(TreeWhen::Now, 1, RulePriority::Normal);
    if let Some(other) = tree.states.get_mut(3) {
        other.rules.push(back);
    }
    if let Some(here) = tree.states.get_mut(1) {
        let on = rule(TreeWhen::Now, 3, RulePriority::Normal);
        here.rules.push(on);
    }
    assert_eq!(compiled(tree.clone()), ROUND);
    // One way out is enough.
    if let Some(other) = tree.states.get_mut(3) {
        other.rules.clear();
    }
    assert_eq!(compiled(tree), Ok(()));
}

/// `Here` sends to a group that always sends back, choosing as `pick` says
/// between two children scored by `score`.
fn chosen(pick: TreePick, score: TreeScore) -> StateTree {
    use RulePriority::Normal;
    let child = |name| TreeState {
        score: score.clone(),
        rules: vec![rule(TreeWhen::Now, 1, Normal)],
        ..state(name, Some(2))
    };
    let mut tree = StateTree {
        states: vec![
            state("Round", None),
            state("Here", Some(0)),
            state("Group", Some(0)),
            child("One"),
            child("Two"),
        ],
        variables: vec![TreeVariable {
            id: 0,
            name: "worth".into(),
            start: TreeValue::Number(Float::default()),
        }],
        ..StateTree::default()
    };
    if let Some(here) = tree.states.get_mut(1) {
        here.rules.push(rule(TreeWhen::Now, 2, Normal));
    }
    if let Some(group) = tree.states.get_mut(2) {
        group.pick = pick;
    }
    tree
}

#[test]
fn a_choice_that_is_always_made_does_not_stop_a_round() {
    let held = TreeScore::Variable(0);
    assert_eq!(compiled(chosen(TreePick::Highest, held)), ROUND);
    assert_eq!(compiled(chosen(TreePick::Weighted, TreeScore::None)), ROUND);
}

#[test]
fn an_attribute_the_actor_may_lack_can_stop_a_round_at_once() -> Outcome {
    let sample = include_str!("../../../../examples/action_sample/smith.fwdoc");
    let held = visual::document::decode(sample).map_err(|_| "the sample does not decode")?;
    let mut symbols = held.symbols;
    // Without a score nothing is chosen, and then nothing moves.
    symbols.contents.push(Content {
        id: SymbolId::new(held.next_symbol),
        name: "Round".into(),
        what: Held::StateTree(chosen(TreePick::Highest, TreeScore::Attribute(1.into()))),
    });
    compiler::content(&super::named(symbols))?;
    Ok(())
}
