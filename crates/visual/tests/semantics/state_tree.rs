//! A state tree is its states in the order they are read, each under one of
//! the ones before it: kept, checked and changed whole.

use super::support::{Fixture, Made, Outcome};
use visual::authoring::Refactor;
use visual::document::{decode, encode};
use visual::graph::{Float, SymbolId};
use visual::semantic::{
    Act, Check, ContentError, Held, RulePriority, StateTree, TreeRule, TreeState, TreeTask,
    TreeWhen,
};

fn state(name: &str, parent: Option<u16>) -> TreeState {
    TreeState {
        name: name.into(),
        parent,
        ..TreeState::default()
    }
}

fn rule(when: TreeWhen, to: u16) -> TreeRule {
    TreeRule {
        when,
        to,
        priority: RulePriority::Normal,
    }
}

fn seconds(value: f64) -> Made<Float> {
    Float::new(value).ok_or_else(|| "not finite".into())
}

/// Root with Idle and Combat, which holds Attack and Recover.
fn fighter() -> Made<StateTree> {
    let mut held = StateTree {
        states: vec![
            state("Alive", None),
            state("Idle", Some(0)),
            state("Combat", Some(0)),
            state("Attack", Some(2)),
            state("Recover", Some(2)),
        ],
    };
    if let Some(idle) = held.states.get_mut(1) {
        idle.rules.push(rule(TreeWhen::Event("Engage".into()), 2));
    }
    if let Some(combat) = held.states.get_mut(2) {
        combat.tags.push("State.Combat".into());
        combat.requires = "Can.Fight".into();
    }
    if let Some(attack) = held.states.get_mut(3) {
        attack.tasks.push(TreeTask::Game("Swing".into()));
        attack.tasks.push(TreeTask::Wait(seconds(0.5)?));
        attack.rules.push(rule(TreeWhen::Succeeded, 4));
        attack.rules.push(TreeRule {
            when: TreeWhen::Failed,
            to: 1,
            priority: RulePriority::Critical,
        });
    }
    if let Some(recover) = held.states.get_mut(4) {
        recover.rules.push(rule(TreeWhen::After(seconds(1.0)?), 1));
        recover.rules.push(rule(TreeWhen::Tick, 3));
    }
    Ok(held)
}

fn kept(fixture: &mut Fixture, what: StateTree) -> Made<SymbolId> {
    let id = fixture.declare(&Refactor::CreateStateTree)?;
    let what = Box::new(Held::StateTree(what));
    fixture.plan_commit(&Refactor::SetContent { id, what })?;
    Ok(id)
}

#[test]
fn a_new_tree_is_one_root_and_is_changed_and_undone_whole() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = kept(&mut fixture, fighter()?)?;
    let symbols = fixture.authoring.symbols();
    let held = symbols.content(id).and_then(|held| held.state_tree());
    assert_eq!(held, Some(&fighter()?));
    fixture.undo()?;
    let symbols = fixture.authoring.symbols();
    let fresh = symbols.content(id).and_then(|held| held.state_tree());
    assert_eq!(fresh.map(|held| held.states.len()), Some(1));
    Ok(())
}

#[test]
fn a_tree_survives_encoding_unchanged_in_the_schema_that_holds_it() -> Outcome {
    let mut fixture = Fixture::new()?;
    kept(&mut fixture, fighter()?)?;
    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    assert!(text.starts_with("frameworks-document 12\n"), "{text}");
    let again = decode(&text).map_err(|_| "the document did not decode")?;
    assert_eq!(again, data);
    // An older schema does not have the record.
    let older = text.replacen("frameworks-document 12", "frameworks-document 11", 1);
    assert!(decode(&older).is_err());
    Ok(())
}

#[test]
fn a_tree_that_cannot_be_run_is_refused_and_changes_nothing() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = kept(&mut fixture, fighter()?)?;
    let before = fixture.authoring.symbols().clone();
    let spoil = |at: usize, change: &dyn Fn(&mut TreeState)| -> Made<StateTree> {
        let mut held = fighter()?;
        change(held.states.get_mut(at).ok_or("no state")?);
        Ok(held)
    };
    let wrong = [
        (StateTree { states: Vec::new() }, ContentError::StateOrder),
        (spoil(0, &|s| s.parent = Some(0))?, ContentError::StateOrder),
        (spoil(1, &|s| s.parent = None)?, ContentError::StateOrder),
        (spoil(3, &|s| s.parent = Some(1))?, ContentError::StateOrder),
        (spoil(1, &|s| s.name = "".into())?, ContentError::StateName),
        (
            spoil(1, &|s| s.name = "Combat".into())?,
            ContentError::RepeatedState,
        ),
        (
            spoil(1, &|s| s.tags.push("not a tag!".into()))?,
            ContentError::StateTag,
        ),
        (
            spoil(1, &|s| s.requires = "..".into())?,
            ContentError::StateTag,
        ),
        (
            spoil(1, &|s| s.rules.push(rule(TreeWhen::Tick, 9)))?,
            ContentError::StateRule,
        ),
        (
            spoil(1, &|s| s.rules.push(rule(TreeWhen::Event("".into()), 0)))?,
            ContentError::StateRule,
        ),
        (
            spoil(1, &|s| s.tasks.push(TreeTask::Game("".into())))?,
            ContentError::StateTasks,
        ),
    ];
    for (what, expected) in wrong {
        assert_eq!(what.admit(), Err(expected), "{what:?}");
        let what = Box::new(Held::StateTree(what));
        assert!(fixture.plan(&Refactor::SetContent { id, what }).is_err());
    }
    assert_eq!(*fixture.authoring.symbols(), before);
    Ok(())
}

#[test]
fn a_path_cannot_go_deeper_or_hold_more_tasks_than_the_runtime_does() -> Outcome {
    let mut held = StateTree::new();
    let mut at = 0;
    for _ in 0..7 {
        at = held.add_child(at).ok_or("no child")?;
    }
    assert_eq!(held.admit(), Ok(()));
    let mut deeper = held.clone();
    deeper.add_child(at).ok_or("no child")?;
    assert_eq!(deeper.admit(), Err(ContentError::StateDepth));
    for state in held.states.iter_mut().take(3) {
        for _ in 0..6 {
            state.tasks.push(TreeTask::Wait(seconds(1.0)?));
        }
    }
    assert_eq!(held.admit(), Err(ContentError::StateTasks));
    Ok(())
}

fn names(held: &StateTree) -> Vec<&str> {
    held.states.iter().map(|state| &*state.name).collect()
}

#[test]
fn a_state_is_removed_with_its_subtree_and_rules_follow() -> Outcome {
    let mut held = fighter()?;
    assert!(held.remove(2));
    assert_eq!(names(&held), ["Alive", "Idle"]);
    let idle = held.states.get(1).ok_or("no idle")?;
    assert!(
        idle.rules.is_empty(),
        "a rule to a removed state goes with it"
    );
    assert_eq!(held.admit(), Ok(()));
    assert!(!held.remove(0), "the root stays");

    let mut held = fighter()?;
    assert!(held.remove(1));
    let attack = held.states.get(2).ok_or("no attack")?;
    assert_eq!(attack.parent, Some(1));
    assert_eq!(attack.rules.first().map(|rule| rule.to), Some(3));
    assert_eq!(held.admit(), Ok(()));
    Ok(())
}

#[test]
fn a_state_moves_among_its_siblings_with_its_subtree() -> Outcome {
    let mut held = fighter()?;
    assert_eq!(held.shift(2, true), Some(1));
    assert_eq!(
        names(&held),
        ["Alive", "Combat", "Attack", "Recover", "Idle"]
    );
    let idle = held.states.get(4).ok_or("no idle")?;
    assert_eq!(
        idle.rules.first().map(|rule| rule.to),
        Some(1),
        "rules follow"
    );
    assert_eq!(held.admit(), Ok(()));
    assert_eq!(held.shift(1, false), Some(2));
    assert_eq!(held, fighter()?);
    assert_eq!(held.shift(1, true), None, "the first has no one above");
    assert_eq!(held.shift(4, false), None);
    Ok(())
}

#[test]
fn a_tree_asks_and_acts_on_the_other_systems_as_a_dialogue_does() -> Outcome {
    let mut fixture = Fixture::new()?;
    let greeting = fixture.declare(&Refactor::CreateDialogue)?;
    let mut tree = fighter()?;
    let idle = tree.states.get_mut(1).ok_or("no state")?;
    idle.asks = Check::Item {
        key: 2,
        at_least: 1,
    };
    idle.tasks
        .push(TreeTask::Do(Act::TakeItem { key: 2, count: 1 }));
    idle.tasks.push(TreeTask::Do(Act::StartQuest(0)));
    idle.tasks.push(TreeTask::Talk(Some(greeting)));
    idle.tasks.push(TreeTask::Talk(None));
    let id = kept(&mut fixture, tree.clone())?;
    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    assert!(text.contains("asks item 2 1"), "{text}");
    assert!(text.contains("do take 2 1") && text.contains("do start 0"));
    let back = decode(&text).map_err(|_| "the document did not decode")?;
    let held = back.symbols.content(id).and_then(|held| held.state_tree());
    assert_eq!(held, Some(&tree));
    // The dialogue a state runs is named by the tree.
    let content = fixture.authoring.symbols().content(id).ok_or("gone")?;
    assert!(content.mentions(greeting));
    let held = fixture.authoring.symbols().content(id);
    assert!(held.is_some_and(|held| !held.mentions(SymbolId::new(9999))));
    Ok(())
}
