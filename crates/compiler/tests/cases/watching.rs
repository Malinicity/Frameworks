//! A query that asks again while its state is active, and the conditions that
//! read what it saw.

use super::*;
use visual::semantic::{Amount, Compare, TreeCompare, TreeValue, TreeVariable, Watch};

fn variable(name: &str, start: TreeValue) -> TreeVariable {
    TreeVariable {
        id: 0,
        name: name.into(),
        start,
    }
}

/// Watches four times a second, and strikes only what is within its reach.
pub(crate) fn lookout(query: SymbolId) -> Result<StateTree, &'static str> {
    use RulePriority::Normal;
    let mut tree = StateTree {
        issued: 0,
        states: vec![
            state("Lookout", None),
            state("Watching", Some(0)),
            state("Waiting", Some(1)),
            state("Strike", Some(1)),
        ],
        variables: vec![
            variable("spot", TreeValue::Place),
            variable("seen", TreeValue::Flag(true)),
            variable("distance", TreeValue::Number(seconds(0.0)?)),
            variable("unseen", TreeValue::Number(seconds(0.0)?)),
            variable("reach", TreeValue::Number(seconds(2.0)?)),
        ],
    };
    if let Some(watching) = tree.states.get_mut(1) {
        watching.tasks.push(TreeTask::Watch(Watch {
            query: Some(query),
            into: Some(0),
            every: Amount::Fixed(seconds(0.25)?),
            seen: Some(1),
            distance: Some(2),
            unseen: Some(3),
        }));
    }
    if let Some(waiting) = tree.states.get_mut(2) {
        waiting.rules.push(rule(TreeWhen::Tick, 3, Normal));
    }
    if let Some(strike) = tree.states.get_mut(3) {
        strike.compares.push(TreeCompare {
            or: false,
            variable: 2,
            op: Compare::AtMost,
            value: Amount::Variable(4),
        });
        let rest = TreeWhen::Event("Rest".into());
        strike.rules.push(rule(rest, 2, Normal));
    }
    Ok(tree)
}

#[test]
fn two_watches_of_one_path_do_not_keep_the_same_variable() -> Outcome {
    let mut tree = lookout(SymbolId::new(2))?;
    let again = tree.states.get(1).and_then(|held| held.tasks.first());
    let again = again.ok_or("no watch")?.clone();
    if let Some(waiting) = tree.states.get_mut(2) {
        waiting.tasks.push(again);
    }
    let symbols = symbols_with(vec![("Lookout", tree)], vec![("Flank", flank()?)]);
    assert_eq!(
        compiler::content(&named(symbols)),
        Err("Two watches of one path keep what they see in the same variable.")
    );
    Ok(())
}
