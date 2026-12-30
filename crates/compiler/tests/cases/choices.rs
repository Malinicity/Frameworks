//! The least and the most a tree or a query can hold. What is written for them
//! has to compile, whatever was chosen in the editor.

use super::{rule, seconds, state};
use visual::semantic::{
    Act, Check, Query, QueryField, RowRef, RulePriority, StateTree, TestPart, TreeTask, TreeWhen,
};

/// Every action a state can do; counting is a dialogue's own.
const ACTS: [(&str, Act); 10] = [
    ("Send", Act::SendEvent(RowRef::Number(7))),
    ("Tag", Act::AddTag(RowRef::Number(3))),
    ("Untag", Act::RemoveTag(RowRef::Number(3))),
    (
        "Give",
        Act::GiveItem {
            key: RowRef::Number(0),
            count: 1,
        },
    ),
    (
        "Take",
        Act::TakeItem {
            key: RowRef::Number(0),
            count: 1,
        },
    ),
    ("Start", Act::StartQuest(RowRef::Number(0))),
    ("Happen", Act::QuestEvent(RowRef::Number(5))),
    ("Cue", Act::PlayCue(RowRef::Number(1))),
    ("Activate", Act::ActivateAbility(RowRef::Number(0))),
    (
        "Trade",
        Act::Trade {
            key: RowRef::Number(0),
            count: 1,
            give: RowRef::Number(1),
            units: 2,
        },
    ),
];

const ASKS: [(&str, Check); 3] = [
    (
        "Owns",
        Check::Item {
            key: RowRef::Number(0),
            at_least: 2,
        },
    ),
    (
        "Stands",
        Check::Quest {
            key: RowRef::Number(0),
            state: 1,
        },
    ),
    (
        "Measures",
        Check::Attribute {
            key: RowRef::Number(0),
            at_least: 10,
        },
    ),
];

/// One state for each action and each condition, and a rule of each kind.
pub fn every() -> Result<StateTree, &'static str> {
    use RulePriority::{Critical, High, Normal};
    let mut tree = StateTree {
        states: vec![state("Every", None)],
        ..StateTree::default()
    };
    for (name, act) in ACTS {
        let mut held = state(name, Some(0));
        held.tasks.push(TreeTask::Do(act));
        tree.states.push(held);
    }
    for (name, asks) in ASKS {
        let mut held = state(name, Some(0));
        held.asks = asks;
        tree.states.push(held);
    }
    let mut needs = state("Needs", Some(0));
    needs.requires = vec!["State.Ready".into()];
    needs.tags.push("State.Busy".into());
    needs.tasks.push(TreeTask::Game("Do.Something".into()));
    needs.tasks.push(TreeTask::Wait(seconds(1.0)?));
    tree.states.push(needs);
    if let Some(root) = tree.states.first_mut() {
        root.rules = vec![
            rule(TreeWhen::Tick, 1, Normal),
            rule(TreeWhen::After(seconds(3.0)?), 2, High),
            rule(TreeWhen::Event("Stop".into()), 3, Critical),
            rule(TreeWhen::Succeeded, 4, High),
            rule(TreeWhen::Failed, 5, Critical),
        ];
    }
    Ok(tree)
}

/// A state that only lets time pass: nothing to ask of the board.
pub fn timer() -> Result<StateTree, &'static str> {
    let mut waiting = state("Waiting", Some(0));
    waiting.tasks.push(TreeTask::Wait(seconds(1.0)?));
    Ok(StateTree {
        states: vec![state("Timer", None), waiting],
        ..StateTree::default()
    })
}

/// A tree with nothing in it.
pub fn bare() -> StateTree {
    StateTree {
        states: vec![state("Bare", None)],
        ..StateTree::default()
    }
}

/// A query with these tests alone: none, or arithmetic only.
pub fn sparse(words: &[&str]) -> Result<Query, &'static str> {
    let mut query = Query {
        bound: Vec::new(),
        tests: Vec::new(),
        ..Query::default()
    };
    for word in words {
        query.add_test(word).map_err(|_| "test")?;
    }
    Ok(query)
}

/// A query with each shape of points the editor offers, a curve each and a
/// pick of its own.
pub fn shaped(shape: &str, curve: &str, pick: &str) -> Result<Query, &'static str> {
    let mut query = sparse(&["distance"])?;
    for (field, text) in [
        (QueryField::Generator, shape),
        (QueryField::Test(0, TestPart::Curve), curve),
        (QueryField::Pick, pick),
    ] {
        query.set(field, text).map_err(|_| "set")?;
    }
    Ok(query)
}

/// Fine while the first item is held: told to check, a hero that is Fine
/// enters it again rather than pass on to Hurt.
pub fn watch() -> StateTree {
    let mut fine = state("Fine", Some(0));
    fine.asks = Check::Item {
        key: RowRef::Number(0),
        at_least: 1,
    };
    fine.tasks
        .push(TreeTask::Do(Act::StartQuest(RowRef::Number(0))));
    let mut root = state("Watch", None);
    for (to, reselect) in [(1, true), (2, false)] {
        let check = TreeWhen::Event("Check".into());
        let mut held = rule(check, to, RulePriority::Normal);
        held.reselect = reselect;
        root.rules.push(held);
    }
    StateTree {
        states: vec![root, fine, state("Hurt", Some(0))],
        ..StateTree::default()
    }
}
