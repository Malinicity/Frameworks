//! Local values: what a state needs of one, what a task writes into it, and the
//! place a query leaves in one.

use super::*;
use visual::semantic::{TreeNeed, TreeValue, TreeVariable};

fn variable(name: &str, start: TreeValue) -> TreeVariable {
    TreeVariable {
        id: 0,
        name: name.into(),
        start,
    }
}

fn write(variable: u16, add: bool, value: f64) -> Result<TreeTask, &'static str> {
    Ok(TreeTask::Write {
        variable,
        add,
        value: seconds(value)?,
    })
}

/// Counts two hits and is full; looking leaves the place it found.
pub(crate) fn counter(query: SymbolId) -> Result<StateTree, &'static str> {
    use RulePriority::Normal;
    let mut tree = StateTree {
        issued: 0,
        states: vec![
            state("Counter", None),
            state("Idle", Some(0)),
            state("Count", Some(0)),
            state("Full", Some(0)),
            state("Seek", Some(0)),
        ],
        variables: vec![
            variable("hits", TreeValue::Whole(0)),
            variable("spot", TreeValue::Place),
            variable("ready", TreeValue::Flag(false)),
            variable("ratio", TreeValue::Number(seconds(0.5)?)),
        ],
    };
    if let Some(idle) = tree.states.get_mut(1) {
        idle.rules.push(rule(TreeWhen::Tick, 3, Normal));
        let hit = TreeWhen::Event("Hit".into());
        idle.rules.push(rule(hit, 2, Normal));
        let look = TreeWhen::Event("Look".into());
        idle.rules.push(rule(look, 4, Normal));
    }
    if let Some(count) = tree.states.get_mut(2) {
        count.tasks.push(write(0, true, 1.0)?);
        count.tasks.push(write(2, false, 1.0)?);
        count.tasks.push(write(3, true, 0.25)?);
        count.rules.push(rule(TreeWhen::Succeeded, 1, Normal));
    }
    if let Some(full) = tree.states.get_mut(3) {
        full.needs = Some(TreeNeed {
            variable: 0,
            at_least: seconds(2.0)?,
        });
    }
    if let Some(seek) = tree.states.get_mut(4) {
        seek.tasks.push(TreeTask::Query(Some(query), Some(1)));
        seek.rules.push(rule(TreeWhen::Succeeded, 1, Normal));
    }
    Ok(tree)
}

#[test]
fn a_variable_takes_only_what_its_kind_holds() -> Outcome {
    let cases = [
        (
            2,
            false,
            2.0,
            "A flag is set to 0 or 1, and nothing is added to it.",
        ),
        (
            2,
            true,
            1.0,
            "A flag is set to 0 or 1, and nothing is added to it.",
        ),
        (
            0,
            false,
            0.5,
            "A whole number variable takes whole numbers.",
        ),
    ];
    for (at, add, value, expected) in cases {
        let mut tree = counter(SymbolId::new(1))?;
        tree.states.truncate(3);
        if let Some(idle) = tree.states.get_mut(1) {
            idle.rules.clear();
        }
        if let Some(count) = tree.states.get_mut(2) {
            count.tasks = vec![write(at, add, value)?];
        }
        let refused = compiler::content(&symbols(vec![("Counter", tree)]));
        assert_eq!(refused, Err(expected));
    }
    Ok(())
}
