//! A state tree is its states in the order they are read, each under one of
//! the ones before it: kept, checked and changed whole.

use super::support::{Fixture, Made, Outcome};
use visual::authoring::Refactor;
use visual::document::{decode, encode};
use visual::graph::{Float, SymbolId};
use visual::semantic::{
    Act, Check, ContentError, Held, REMOVED, RulePriority, StateTree, TagAsk, TreeField, TreeLink,
    TreeNeed, TreePick, TreeRule, TreeScore, TreeState, TreeTask, TreeValue, TreeVariable,
    TreeWhen, VariablePart, Weight,
};

/// A counter, a flag, a ratio and a place, needed and written.
/// Scores and weights on the children of the states that choose among them.
fn give_choices(held: &mut StateTree) {
    if let Some(combat) = held.states.get_mut(2) {
        combat.pick = TreePick::Highest;
    }
    if let Some(attack) = held.states.get_mut(3) {
        attack.score = TreeScore::Variable(2);
        attack.weight = Weight(3);
    }
    if let Some(recover) = held.states.get_mut(4) {
        recover.score = TreeScore::Attribute(2.into());
        let mut link = TreeLink::new(SymbolId::new(9));
        link.bind("their total", Some(0));
        link.bind("their ratio", Some(2));
        recover.runs = Some(link);
        recover.breakpoint = true;
    }
    if let Some(alive) = held.states.get_mut(0) {
        alive.pick = TreePick::Weighted;
    }
}

fn give_variables(held: &mut StateTree) -> Made<()> {
    let variables = [
        ("tries", TreeValue::Whole(3)),
        ("ready", TreeValue::Flag(true)),
        ("ratio", TreeValue::Number(seconds(0.5)?)),
        ("spot", TreeValue::Place),
    ];
    held.variables = variables
        .into_iter()
        .map(|(name, start)| TreeVariable {
            id: 0,
            name: name.into(),
            start,
        })
        .collect();
    if let Some(idle) = held.states.get_mut(1) {
        idle.needs = Some(TreeNeed {
            variable: 1,
            at_least: seconds(1.0)?,
        });
    }
    if let Some(attack) = held.states.get_mut(3) {
        attack.tasks.push(TreeTask::Write {
            variable: 0,
            add: true,
            value: seconds(1.0)?,
        });
        attack.tasks.push(TreeTask::Query(None, Some(3)));
    }
    Ok(())
}

fn state(name: &str, parent: Option<u16>) -> TreeState {
    TreeState {
        name: name.into(),
        parent,
        ..TreeState::default()
    }
}

fn rule(when: TreeWhen, to: u16) -> TreeRule {
    TreeRule {
        id: 0,
        when,
        to,
        priority: RulePriority::Normal,
        reselect: false,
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
        ..StateTree::default()
    };
    if let Some(idle) = held.states.get_mut(1) {
        idle.rules.push(rule(TreeWhen::Event("Engage".into()), 2));
    }
    if let Some(combat) = held.states.get_mut(2) {
        combat.tags.push("State.Combat".into());
        combat.requires = vec!["Can.Fight".into()];
    }
    if let Some(attack) = held.states.get_mut(3) {
        attack.tasks.push(TreeTask::Game("Swing".into()));
        attack.tasks.push(TreeTask::Wait(seconds(0.5)?));
        attack.rules.push(rule(TreeWhen::Succeeded, 4));
        attack.rules.push(TreeRule {
            id: 0,
            when: TreeWhen::Failed,
            to: 1,
            priority: RulePriority::Critical,
            reselect: true,
        });
    }
    if let Some(recover) = held.states.get_mut(4) {
        recover.rules.push(rule(TreeWhen::After(seconds(1.0)?), 1));
        recover.rules.push(rule(TreeWhen::Tick, 3));
    }
    give_variables(&mut held)?;
    give_choices(&mut held);
    held.number();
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
        (StateTree::default(), ContentError::StateOrder),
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
            spoil(1, &|s| s.requires = vec!["..".into()])?,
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
    let to = idle.rules.first().map(|rule| rule.to);
    assert_eq!(to, Some(REMOVED), "a rule to a removed state says so");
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
        key: 2.into(),
        at_least: 1,
    };
    idle.tasks.push(TreeTask::Do(Act::TakeItem {
        key: 2.into(),
        count: 1,
    }));
    idle.tasks.push(TreeTask::Do(Act::StartQuest(0.into())));
    idle.tasks.push(TreeTask::Talk(Some(greeting)));
    idle.tasks.push(TreeTask::Talk(None));
    tree.number();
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

#[test]
fn taking_a_variable_away_or_changing_it_lets_go_of_what_used_it() -> Outcome {
    let mut held = fighter()?;
    held.admit().map_err(|why| why.message())?;
    assert_eq!(held.add_variable("number"), Some(4));
    assert_eq!(held.variables.last().map(|held| &*held.name), Some("value"));
    held.set_variable(4, VariablePart::Name, "heat")?;
    held.set_variable(4, VariablePart::Start, "2.5")?;
    assert_eq!(
        held.variables.get(4).map(|held| held.start.shown()),
        Some("2.5".into())
    );
    assert!(held.set_variable(3, VariablePart::Start, "1").is_err());

    // The flag goes: what needed it says so, and later places close up.
    assert!(held.remove_variable(1));
    held.admit().map_err(|why| why.message())?;
    let need = held.states.get(1).and_then(|idle| idle.needs);
    assert_eq!(need.map(|need| need.variable), Some(REMOVED));
    let attack = held.states.get(3).ok_or("no attack")?;
    assert!(attack.tasks.contains(&TreeTask::Query(None, Some(2))));

    // The counter becomes a place: nothing can write it any more.
    held.pick_kind(0, "place")?;
    held.admit().map_err(|why| why.message())?;
    let attack = held.states.get(3).ok_or("no attack")?;
    let writes = |task: &&TreeTask| matches!(task, TreeTask::Write { .. });
    assert_eq!(attack.tasks.iter().filter(writes).count(), 0);

    held.set_variable(0, VariablePart::Name, "spot")?;
    assert_eq!(held.admit(), Err(ContentError::StateVariable));
    Ok(())
}

#[test]
fn a_task_may_be_optional_and_keeps_that_when_one_before_it_goes() -> Outcome {
    let mut held = fighter()?;
    let attack = held.states.get_mut(3).ok_or("no state")?;
    assert!(!attack.is_optional(1));
    attack.toggle_optional(1);
    attack.toggle_optional(7);
    assert!(attack.is_optional(1), "the second task");
    assert!(!attack.is_optional(7), "there is no eighth task");

    let mut fixture = Fixture::new()?;
    kept(&mut fixture, held.clone())?;
    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    assert!(text.contains("\noptional 1\n"), "{text}");
    assert_eq!(decode(&text).map_err(|_| "no decode")?, data);
    let beyond = text.replacen("\noptional 1\n", "\noptional 7\n", 1);
    assert!(decode(&beyond).is_err(), "it names no task");

    let attack = held.states.get_mut(3).ok_or("no state")?;
    assert!(attack.remove_task(0));
    assert!(attack.is_optional(0) && !attack.is_optional(1));
    assert!(!attack.remove_task(5));
    Ok(())
}

#[test]
fn a_game_task_keeps_the_values_it_is_written_with() -> Outcome {
    let mut fixture = Fixture::new()?;
    kept(&mut fixture, fighter()?)?;
    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    let valued = |values: &str| {
        let line = ["game \"Swing\" ", values].concat();
        text.replacen("frameworks-document 12", "frameworks-document 23", 1)
            .replacen("game \"Swing\"", &line, 1)
    };
    let said = valued("3 @Ranges.Melee.radius");
    let read = decode(&said).map_err(|_| "a task does not take values")?;
    assert_eq!(encode(&read).map_err(|_| "no encode")?, said);
    assert!(decode(&valued("1 2 3 4")).is_ok());
    assert!(decode(&valued("1 2 3 4 5")).is_err(), "four at most");
    assert!(decode(&valued("far")).is_err(), "a number or a cell");
    let older = said.replacen("frameworks-document 23", "frameworks-document 22", 1);
    assert!(decode(&older).is_err(), "no older format says it");
    Ok(())
}

#[test]
fn what_a_variable_takes_with_it_leaves_the_optional_tasks_optional() -> Outcome {
    let mut held = StateTree::new();
    held.add_variable("number").ok_or("no variable")?;
    let write = TreeTask::Write {
        variable: 0,
        add: false,
        value: seconds(1.0)?,
    };
    let root = held.states.first_mut().ok_or("no state")?;
    root.tasks = vec![write.clone(), TreeTask::Wait(seconds(1.0)?)];
    root.toggle_optional(1);
    let mut read = held.clone();
    assert!(held.remove_variable(0));
    let root = held.states.first().ok_or("no state")?;
    assert_eq!(root.tasks.len(), 2, "the write stays and says it is broken");
    assert!(root.is_optional(1));
    assert_eq!(held.admit(), Ok(()));

    // A value read from the game is never written. Attributes count from one, so
    // one starts at the first of them rather than at none.
    read.pick_kind(0, "ratio")?;
    let started = read.variables.first().map(|held| held.start.clone());
    assert_eq!(started, Some(TreeValue::Ratio(1.into(), 1.into())));
    read.pick_kind(0, "attribute")?;
    let started = read.variables.first().map(|held| held.start.clone());
    assert_eq!(started, Some(TreeValue::Attribute(1.into())));
    let root = read.states.first().ok_or("no state")?;
    assert_eq!(root.tasks.len(), 1);
    assert!(root.is_optional(0));
    let root = read.states.first_mut().ok_or("no state")?;
    root.tasks.push(write);
    assert_eq!(read.admit(), Err(ContentError::StateVariable));
    Ok(())
}

/// Whether an ability could be activated is a value of the game like the others:
/// read, needed, never written, and said only by a schema that knows it.
#[test]
fn a_tree_may_need_an_ability_the_actor_could_activate() -> Outcome {
    let mut held = StateTree::new();
    held.add_variable("flag").ok_or("no variable")?;
    held.variables[0].name = "bolt".into();
    held.pick_kind(0, "ready")?;
    let started = held.variables.first().map(|held| held.start.clone());
    assert_eq!(
        started,
        Some(TreeValue::Ready(0.into())),
        "abilities count from none"
    );
    assert_eq!(TreeValue::Ready(2.into()).rows(), Some(("Ability", 0)));
    assert!(TreeValue::Ready(2.into()).is_read());
    held.variables[0].start = TreeValue::Ready(2.into());
    let at = held.add_child(0).ok_or("no child")?;
    held.states[at].needs = Some(TreeNeed {
        variable: 0,
        at_least: seconds(1.0)?,
    });
    assert_eq!(held.admit(), Ok(()));

    let mut written = held.clone();
    written.states[0].tasks.push(TreeTask::Write {
        variable: 0,
        add: false,
        value: seconds(1.0)?,
    });
    assert_eq!(written.admit(), Err(ContentError::StateVariable));

    let mut fixture = Fixture::new()?;
    kept(&mut fixture, held)?;
    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    assert!(text.starts_with("frameworks-document 13\n"), "{text}");
    assert!(text.contains("variable \"bolt\" ready 2"), "{text}");
    let again = decode(&text).map_err(|_| "the document did not decode")?;
    assert_eq!(again, data);
    let older = text.replacen("frameworks-document 13", "frameworks-document 12", 1);
    assert!(decode(&older).is_err());
    Ok(())
}

/// A state may ask for all, any or none of several tags, as a tag query does.
#[test]
fn a_state_may_need_any_or_none_of_several_tags() -> Outcome {
    let mut held = StateTree::new();
    let at = held.add_child(0).ok_or("no child")?;
    let state = &mut held.states[at];
    state.set(TreeField::Requires, "Is.Hurt, Is.Scared")?;
    assert_eq!(state.shown(TreeField::Requires), "Is.Hurt, Is.Scared");
    assert_eq!(state.matching, TagAsk::All);
    state.matching = TagAsk::Absent;
    assert_eq!(held.admit(), Ok(()));
    let mut wrong = held.clone();
    wrong.states[at].requires.push("..".into());
    assert_eq!(wrong.admit(), Err(ContentError::StateTag));

    let mut fixture = Fixture::new()?;
    kept(&mut fixture, held)?;
    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    assert!(text.starts_with("frameworks-document 13\n"), "{text}");
    assert!(text.contains("match none"), "{text}");
    let again = decode(&text).map_err(|_| "the document did not decode")?;
    assert_eq!(again, data);
    let older = text.replacen("frameworks-document 13", "frameworks-document 12", 1);
    assert!(decode(&older).is_err());
    Ok(())
}

/// An actor the game names: needed, aimed at, and never written by a task.
#[test]
fn a_tree_may_aim_an_ability_at_an_actor_the_game_names() -> Outcome {
    let mut held = StateTree::new();
    held.add_variable("actor").ok_or("no variable")?;
    held.variables[0].name = "prey".into();
    let at = held.add_child(0).ok_or("no child")?;
    held.states[at].needs = Some(TreeNeed {
        variable: 0,
        at_least: seconds(1.0)?,
    });
    held.states[at].tasks.push(TreeTask::Aim {
        ability: 0.into(),
        event: 1.into(),
        target: 0,
    });
    assert_eq!(held.admit(), Ok(()));
    let mut wrong = held.clone();
    wrong.states[at].tasks.push(TreeTask::Write {
        variable: 0,
        add: false,
        value: seconds(1.0)?,
    });
    assert_eq!(wrong.admit(), Err(ContentError::StateVariable));
    let mut scored = held.clone();
    scored.states[at].score = TreeScore::Variable(0);
    assert_eq!(scored.admit(), Err(ContentError::StateVariable));

    let mut fixture = Fixture::new()?;
    kept(&mut fixture, held.clone())?;
    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    assert!(text.starts_with("frameworks-document 13\n"), "{text}");
    assert!(text.contains("variable \"prey\" actor\n"), "{text}");
    assert!(text.contains("aim 0 1 0\n"), "{text}");
    let again = decode(&text).map_err(|_| "the document did not decode")?;
    assert_eq!(again, data);
    let older = text.replacen("frameworks-document 13", "frameworks-document 12", 1);
    assert!(decode(&older).is_err());

    // A kind that names no actor lets go of the task that aimed at it.
    held.pick_kind(0, "number")?;
    assert!(held.states[at].tasks.is_empty());
    assert_eq!(held.admit(), Ok(()));
    Ok(())
}

#[test]
fn every_part_keeps_an_identity_that_is_never_given_again() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = kept(&mut fixture, fighter()?)?;
    let held = |fixture: &Fixture| -> Made<StateTree> {
        let symbols = fixture.authoring.symbols();
        let tree = symbols.content(id).and_then(|held| held.state_tree());
        Ok(tree.ok_or("no tree")?.clone())
    };
    let change = |fixture: &mut Fixture, what: StateTree| {
        let what = Box::new(Held::StateTree(what));
        fixture.plan_commit(&Refactor::SetContent { id, what })
    };
    let first = held(&fixture)?;
    let mut given: Vec<u32> = first.identities().collect();
    assert!(given.iter().all(|id| *id != 0), "{given:?}");
    given.sort_unstable();
    given.dedup();
    assert_eq!(given.len(), first.identities().count());
    assert!(!first.renumbered());

    // Reorder and rename: the same state is the same identity.
    let idle = first.states[1].id;
    let mut moved = first.clone();
    let at = moved.shift(1, false).ok_or("no sibling below")?;
    moved.states[at].name = "Waiting".into();
    change(&mut fixture, moved)?;
    let moved = held(&fixture)?;
    assert_eq!(moved.states[at].id, idle);
    assert!(moved.renumbered());

    // What is deleted leaves its identity spent.
    let mut less = moved.clone();
    let gone = less.states[at].id;
    assert!(less.remove(at));
    change(&mut fixture, less)?;
    let mut more = held(&fixture)?;
    let added = more.add_child(0).ok_or("no child")?;
    change(&mut fixture, more)?;
    let more = held(&fixture)?;
    assert!(more.states[added].id > gone);
    assert!(more.identities().all(|id| id != gone));

    // The counter is kept in the document, and a copy that lost count cannot
    // give an identity again.
    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    let issued = ["\nids ", &more.issued.to_string(), " "].concat();
    assert!(text.contains(&issued), "{text}");
    assert_eq!(decode(&text).map_err(|_| "no decode")?, data);
    let twice = text.replacen(&issued, "\nids 1 ", 1);
    assert!(decode(&twice).is_err(), "identities over the counter");

    let mut repeated = more.clone();
    repeated.states[1].id = repeated.states[0].id;
    assert_eq!(repeated.admit(), Err(ContentError::StateId));
    let mut spent = more;
    spent.issued = u32::MAX;
    spent.add_child(0).ok_or("no child")?;
    assert!(!spent.number());
    let what = Box::new(Held::StateTree(spent));
    assert!(fixture.plan(&Refactor::SetContent { id, what }).is_err());
    Ok(())
}

#[test]
fn what_points_at_a_removed_part_says_so_instead_of_vanishing() -> Outcome {
    let mut held = fighter()?;
    held.number();
    let rules = |tree: &StateTree| tree.states.iter().map(|s| s.rules.len()).sum::<usize>();
    let before = rules(&held);
    let target = held.states.len() - 1;
    let to = u16::try_from(target)?;
    let pointed = held.states.iter().flat_map(|state| &state.rules);
    let pointed = pointed.filter(|rule| rule.to == to).count();
    assert!(pointed > 0, "the fixture points at its last state");
    let own = held.states[target].rules.len();
    assert!(held.remove(target));
    assert_eq!(rules(&held), before - own);
    let broken = held.states.iter().flat_map(|state| &state.rules);
    assert_eq!(broken.filter(|rule| rule.to == REMOVED).count(), pointed);
    assert_eq!(held.admit(), Ok(()), "a draft that can still be edited");

    let mut held = fighter()?;
    let tasks: usize = held.states.iter().map(|state| state.tasks.len()).sum();
    let needs = held.states.iter().filter(|s| s.needs.is_some()).count();
    let variables = held.variables.len();
    for _ in 0..variables {
        assert!(held.remove_variable(0));
    }
    assert_eq!(
        held.states
            .iter()
            .map(|state| state.tasks.len())
            .sum::<usize>(),
        tasks
    );
    let broken = held.states.iter().filter_map(|state| state.needs);
    assert_eq!(
        broken.filter(|need| need.variable == REMOVED).count(),
        needs
    );
    assert_eq!(held.admit(), Ok(()));
    // A variable added later is another one: nothing takes it for the old.
    held.add_variable("number").ok_or("no variable")?;
    let broken = held.states.iter().filter_map(|state| state.needs);
    assert_eq!(
        broken.filter(|need| need.variable == REMOVED).count(),
        needs
    );

    let mut fixture = Fixture::new()?;
    kept(&mut fixture, held)?;
    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    assert!(text.starts_with("frameworks-document 13\n"), "{text}");
    assert!(text.contains("needs gone "), "{text}");
    assert_eq!(decode(&text).map_err(|_| "no decode")?, data);
    Ok(())
}

#[test]
fn rules_and_tasks_move_with_their_identities_and_marks() -> Outcome {
    let mut held = state("Root", None);
    for kind in ["game", "wait", "talk"] {
        held.add_task(kind);
    }
    held.task_ids = vec![1, 2, 3];
    held.toggle_optional(0);
    held.rules = vec![rule(TreeWhen::Tick, 0), rule(TreeWhen::Succeeded, 0)];
    let kinds = held.tasks.clone();

    assert!(held.shift_task(0, false));
    assert_eq!(held.task_ids, [2, 1, 3]);
    assert_eq!(held.tasks.get(1), kinds.first());
    let marked: Vec<usize> = (0..3).filter(|at| held.is_optional(*at)).collect();
    assert_eq!(marked, [1]);
    assert!(held.shift_task(1, false));
    assert!(held.is_optional(2) && !held.is_optional(1));
    assert!(held.shift_rule(1, true));
    let order: Vec<&TreeWhen> = held.rules.iter().map(|rule| &rule.when).collect();
    assert_eq!(order, [&TreeWhen::Succeeded, &TreeWhen::Tick]);

    // Nothing is past either end, and what is not there does not move.
    let before = held.clone();
    assert!(!held.shift_task(0, true) && !held.shift_task(2, false));
    assert!(!held.shift_rule(0, true) && !held.shift_rule(1, false));
    assert!(!held.shift_task(9, true) && !held.shift_rule(9, true));
    assert_eq!(held, before);
    Ok(())
}

/// Tag conditions nest, and a state holds effects. Both are new lines, so a
/// document without them reads and writes as it did.
#[test]
fn tag_conditions_nest_and_a_state_holds_effects() -> Outcome {
    let mut held = StateTree::new();
    let at = held.add_child(0).ok_or("no child")?;
    let state = &mut held.states[at];
    let typed = "Is.Armed, any(Is.Hurt, none(Is.Scared, Is.Calm))";
    state.set(TreeField::Requires, typed)?;
    state.set(TreeField::Effects, "Ward, Deep Chill")?;
    assert_eq!(state.shown(TreeField::Requires), typed);
    assert_eq!(state.shown(TreeField::Effects), "Ward, Deep Chill");
    assert_eq!(state.requires.len(), 1);
    assert_eq!(state.groups.len(), 1);
    for wrong in [
        "some(Is.Hurt)",
        "any(Is.Hurt",
        "Is.Hurt)",
        "any()",
        "any(A) B",
    ] {
        assert!(state.set(TreeField::Requires, wrong).is_err(), "{wrong}");
    }
    assert_eq!(
        state.shown(TreeField::Requires),
        typed,
        "a refusal keeps it"
    );
    assert_eq!(held.admit(), Ok(()));
    let mut wrong = held.clone();
    wrong.states[at].set(TreeField::Requires, "any(lower)")?;
    assert_eq!(wrong.admit(), Err(ContentError::StateTag));
    let mut wrong = held.clone();
    wrong.states[at].set(TreeField::Requires, "A, B, C, D, any(E, F, G, H, I)")?;
    assert_eq!(wrong.admit(), Err(ContentError::StateTag), "too many tags");

    let mut fixture = Fixture::new()?;
    kept(&mut fixture, held)?;
    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    assert!(text.starts_with("frameworks-document 19\n"), "{text}");
    let again = decode(&text).map_err(|_| "the document did not decode")?;
    assert_eq!(again, data);

    let mut fixture = Fixture::new()?;
    kept(&mut fixture, fighter()?)?;
    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    let lines = text.lines();
    let new = lines.filter(|line| line.starts_with("group ") || line.starts_with("effect "));
    assert_eq!(new.count(), 0, "{text}");
    assert_eq!(decode(&text).map_err(|_| "no decode")?, data);
    Ok(())
}

#[test]
fn a_query_asks_again_and_a_condition_compares_two_variables() -> Outcome {
    let mut fixture = Fixture::new()?;
    kept(&mut fixture, fighter()?)?;
    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    let watched = "query none into 3 every @Ranges.Sight.every seen 1 distance 2 unseen 4";
    let said = text
        .replacen("frameworks-document 12", "frameworks-document 24", 1)
        .replacen("state ", "variable \"unseen\" number 0\nstate ", 1)
        .replacen(
            "game \"Swing\"",
            &["needs 2 le variable 4\n", watched].concat(),
            1,
        );
    let read = decode(&said).map_err(|_| "a watch or a compared variable was not read")?;
    let written = encode(&read).map_err(|_| "no encode")?;
    assert!(written.starts_with("frameworks-document 24\n"), "{written}");
    assert!(
        written.lines().any(|line| line.trim() == watched),
        "{written}"
    );
    assert!(written.contains("needs 2 le variable 4"), "{written}");
    assert_eq!(decode(&written).map_err(|_| "no decode")?, read);
    let older = said.replacen("frameworks-document 24", "frameworks-document 23", 1);
    assert!(decode(&older).is_err(), "no older format says it");
    let task = |values: &str| said.replacen(watched, values, 1);
    let untimed = task("query none into 3 seen 1");
    assert!(decode(&untimed).is_err(), "nothing is kept of one look");
    let never = task("query none every 0");
    assert!(decode(&never).is_err(), "no time between looks");
    let varied = task("query none every variable 4");
    assert!(decode(&varied).is_err(), "seconds are a number or a cell");
    let wrong = task("query none every 1 seen 2");
    assert!(decode(&wrong).is_err(), "what was seen is a flag");
    Ok(())
}

#[test]
fn a_variable_says_how_far_a_place_is_and_follows_it() -> Outcome {
    let mut held = fighter()?;
    let home = held.add_variable("place").ok_or("no place")?;
    let away = held.add_variable("distance").ok_or("no distance")?;
    held.set_variable(home, VariablePart::Name, "home")?;
    held.set_variable(away, VariablePart::Name, "away")?;
    held.admit().map_err(|why| why.message())?;
    let to = |held: &StateTree, at: usize| held.variables.get(at).map(|held| held.start.clone());
    let at_home = u16::try_from(home)?;
    // A new one is to the first place there is, and another may be chosen.
    assert!(matches!(to(&held, away), Some(TreeValue::Distance(_))));
    held.pick_source(away, VariablePart::Start, "home")?;
    assert_eq!(to(&held, away), Some(TreeValue::Distance(at_home)));
    assert!(held.set_variable(away, VariablePart::Start, "3").is_err());
    assert!(held.pick_source(away, VariablePart::Start, "away").is_err());

    // Written in the schema that can hold it, and only that one reads it.
    let mut fixture = Fixture::new()?;
    held.number();
    let id = kept(&mut fixture, held.clone())?;
    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    let written = encode(&data).map_err(|_| "no encode")?;
    assert!(written.starts_with("frameworks-document 25\n"), "{written}");
    let line = ["variable \"away\" distance ", &home.to_string()].concat();
    assert!(written.lines().any(|held| held.trim() == line), "{written}");
    let read = decode(&written).map_err(|_| "no decode")?;
    let back = read.symbols.content(id).and_then(|held| held.state_tree());
    assert_eq!(back, Some(&held));
    let older = written.replacen("frameworks-document 25", "frameworks-document 24", 1);
    assert!(decode(&older).is_err(), "no older format says it");

    // It follows its place as variables go, and says when that one is gone.
    assert!(held.remove_variable(1));
    let moved = u16::try_from(home - 1)?;
    assert_eq!(to(&held, away - 1), Some(TreeValue::Distance(moved)));
    held.pick_kind(home - 1, "number")?;
    assert_eq!(to(&held, away - 1), Some(TreeValue::Distance(REMOVED)));
    held.admit().map_err(|why| why.message())?;
    Ok(())
}
