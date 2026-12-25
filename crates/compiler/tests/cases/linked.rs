//! A state that runs another tree: expanded in place, with the variables it
//! names as its own and the rest fresh on every call.

use super::*;
use visual::semantic::{TreeLink, TreePick, TreeScore, TreeValue, TreeVariable};

fn variable(name: &str, start: TreeValue) -> TreeVariable {
    TreeVariable {
        id: 0,
        name: name.into(),
        start,
    }
}

fn add(variable: u16) -> Result<TreeTask, &'static str> {
    Ok(TreeTask::Write {
        variable,
        add: true,
        value: seconds(1.0)?,
    })
}

/// Counts one call of its own and one of the caller's, then is done.
pub(crate) fn step() -> Result<StateTree, &'static str> {
    let mut tree = StateTree {
        issued: 0,
        states: vec![state("Step", None), state("Add", Some(0))],
        variables: vec![
            variable("total", TreeValue::Whole(0)),
            variable("own", TreeValue::Whole(5)),
        ],
    };
    if let Some(held) = tree.states.get_mut(1) {
        held.tasks.push(add(0)?);
        held.tasks.push(add(1)?);
    }
    Ok(tree)
}

/// Runs the step each time it is told to, and counts into its own total.
pub(crate) fn caller(step: SymbolId) -> Result<StateTree, &'static str> {
    use RulePriority::Normal;
    let mut tree = StateTree {
        issued: 0,
        states: vec![
            state("Caller", None),
            state("Idle", Some(0)),
            state("Work", Some(0)),
        ],
        variables: vec![variable("steps", TreeValue::Whole(0))],
    };
    if let Some(idle) = tree.states.get_mut(1) {
        let go = TreeWhen::Event("Go".into());
        idle.rules.push(rule(go, 2, Normal));
    }
    if let Some(work) = tree.states.get_mut(2) {
        let mut link = TreeLink::new(step);
        link.bind("total", Some(0));
        work.runs = Some(link);
        work.rules.push(rule(TreeWhen::Succeeded, 1, Normal));
    }
    Ok(tree)
}

/// Fires its one load while it is eager, else rests. The firing spends both.
pub(crate) fn volley() -> Result<StateTree, &'static str> {
    use RulePriority::Normal;
    let again = |name: &str, to| TreeRule {
        reselect: true,
        ..rule(TreeWhen::Event(name.into()), to, Normal)
    };
    let spend = |variable, value| {
        Ok::<_, &'static str>(TreeTask::Write {
            variable,
            add: true,
            value: seconds(value)?,
        })
    };
    let mut tree = StateTree {
        issued: 0,
        states: vec![
            state("Volley", None),
            state("Fire", Some(0)),
            state("Rest", Some(0)),
        ],
        variables: vec![
            variable("loaded", TreeValue::Whole(1)),
            variable("eager", TreeValue::Whole(2)),
            variable("calm", TreeValue::Whole(1)),
        ],
    };
    if let Some(root) = tree.states.get_mut(0) {
        root.pick = TreePick::Highest;
        root.rules.push(again("Restart", 0));
    }
    if let Some(fire) = tree.states.get_mut(1) {
        fire.needs = Some(TreeNeed {
            variable: 0,
            at_least: seconds(1.0)?,
        });
        fire.score = TreeScore::Variable(1);
        fire.tasks.push(spend(0, -1.0)?);
        fire.tasks.push(spend(1, -2.0)?);
        fire.tasks.push(TreeTask::Wait(seconds(10.0)?));
        fire.rules.push(again("Again", 1));
    }
    if let Some(rest) = tree.states.get_mut(2) {
        rest.score = TreeScore::Variable(2);
    }
    Ok(tree)
}

/// Runs the volley with a load of its own.
pub(crate) fn shooter(volley: SymbolId) -> StateTree {
    let mut tree = StateTree {
        issued: 0,
        states: vec![
            state("Shooter", None),
            state("Work", Some(0)),
            state("Idle", Some(0)),
        ],
        variables: vec![variable("ammo", TreeValue::Whole(1))],
    };
    if let Some(work) = tree.states.get_mut(1) {
        let mut link = TreeLink::new(volley);
        link.bind("loaded", Some(0));
        work.runs = Some(link);
        work.rules
            .push(rule(TreeWhen::Succeeded, 2, RulePriority::Normal));
    }
    tree
}

/// Runs the shooter, which is one tree in another, and hands it a new one.
pub(crate) fn squad(shooter: SymbolId) -> StateTree {
    let mut tree = StateTree {
        states: vec![state("Squad", None), state("Drill", Some(0))],
        ..StateTree::default()
    };
    if let Some(drill) = tree.states.get_mut(1) {
        drill.runs = Some(TreeLink::new(shooter));
        let reload = TreeWhen::Event("Reload".into());
        drill.rules.push(TreeRule {
            reselect: true,
            ..rule(reload, 1, RulePriority::Critical)
        });
    }
    tree
}

fn refused(trees: Vec<(&str, StateTree)>) -> Result<Option<String>, &'static str> {
    compiler::content(&symbols(trees))
}

/// A score kept from when the parent picked the highest does not hide what the
/// state needs: the variable still starts over before the choice reads it.
#[test]
fn what_a_state_needs_starts_over_though_its_score_is_not_asked_for() -> Outcome {
    for pick in [TreePick::Ordered, TreePick::Weighted] {
        let mut inner = StateTree {
            issued: 0,
            states: vec![state("Inner", None), state("Fire", Some(0))],
            variables: vec![
                variable("loaded", TreeValue::Whole(1)),
                variable("eager", TreeValue::Whole(2)),
            ],
        };
        if let Some(root) = inner.states.get_mut(0) {
            root.pick = pick;
        }
        if let Some(fire) = inner.states.get_mut(1) {
            fire.needs = Some(TreeNeed {
                variable: 0,
                at_least: seconds(1.0)?,
            });
            fire.score = TreeScore::Variable(1);
        }
        let mut runner = StateTree {
            issued: 0,
            states: vec![state("Runner", None), state("Work", Some(0))],
            variables: Vec::new(),
        };
        if let Some(work) = runner.states.get_mut(1) {
            work.runs = Some(TreeLink::new(SymbolId::new(2)));
        }
        let text = refused(vec![("Runner", runner), ("Inner", inner)])?.ok_or("nothing")?;
        let started = text
            .split_once("facts.starting(&[")
            .and_then(|(_, rest)| rest.split_once("]);"))
            .map(|(started, _)| started);
        let started = started.ok_or("nothing starts over")?;
        assert!(started.starts_with("(0, "), "{started}");
        assert!(!started.contains("(1, "), "{started}");
    }
    Ok(())
}

#[test]
fn a_tree_that_runs_itself_or_binds_what_is_not_there_is_refused() -> Outcome {
    // The only tree is number one: its own state runs it.
    let tree = caller(SymbolId::new(1))?;
    assert_eq!(
        refused(vec![("Caller", tree)]),
        Err("A tree cannot run itself, directly or through another.")
    );
    let gone = caller(SymbolId::new(7))?;
    assert_eq!(
        refused(vec![("Caller", gone)]),
        Err("A state runs a tree that is not in the document.")
    );
    let step = step()?;
    let bound = |name: &str, of| -> Result<_, &'static str> {
        let mut tree = caller(SymbolId::new(2))?;
        tree.variables
            .push(variable("flag", TreeValue::Flag(false)));
        if let Some(link) = tree.states.get_mut(2).and_then(|held| held.runs.as_mut()) {
            link.bind(name, Some(of));
        }
        Ok(refused(vec![("Caller", tree), ("Step", step.clone())]))
    };
    assert_eq!(
        bound("gone", 0)?,
        Err("A state binds a variable that the tree it runs does not have.")
    );
    assert_eq!(
        bound("own", 1)?,
        Err("A state binds a variable of another kind than the one the tree it runs has.")
    );
    Ok(())
}

#[test]
fn two_trees_that_numbered_their_parts_still_compile_as_one() -> Outcome {
    let written = |mut step: StateTree| {
        let mut caller = caller(SymbolId::new(2))?;
        assert!(step.number() && caller.number());
        refused(vec![("Caller", caller), ("Step", step)])?.ok_or("nothing written")
    };
    let hash = |text: &str| {
        let after = text
            .split_once("mod tree_caller")
            .and_then(|(_, tree)| tree.split_once("fn hash(&self) -> u64 {"));
        after
            .and_then(|(_, rest)| rest.split_once('}'))
            .map(|(hash, _)| hash.to_string())
    };
    let mut step = step()?;
    let was = hash(&written(step.clone())?).ok_or("no hash")?;
    // A part of the tree being run that another replaced is another part.
    assert!(step.number());
    assert!(step.remove(1));
    step.add_child(0).ok_or("no child")?;
    if let Some(held) = step.states.get_mut(1) {
        held.name = "Add".into();
        held.tasks.push(add(0)?);
        held.tasks.push(add(1)?);
    }
    assert_ne!(hash(&written(step)?), Some(was));
    Ok(())
}
