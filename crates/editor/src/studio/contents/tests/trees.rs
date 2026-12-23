//! State trees and spatial queries authored from their panels.

use super::super::Msg;
use super::super::tree::Typed;
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::{DockTab, Message, Studio};
use visual::graph::GraphError;
use visual::semantic::REMOVED;

pub(super) fn tree(studio: &mut Studio, message: super::super::TreeMsg) {
    drop(studio.update(Message::Content(Msg::Tree(message))));
}

pub(super) fn set(studio: &mut Studio, part: visual::semantic::TreeField, text: &str) {
    tree(
        studio,
        super::super::TreeMsg::Type(part, String::from(text)),
    );
    tree(studio, super::super::TreeMsg::Commit(part));
}

pub(super) fn states(studio: &Studio) -> Result<&[visual::semantic::TreeState], GraphError> {
    let held = studio.content().and_then(|held| held.state_tree());
    let held = held.map(|held| held.states.as_slice());
    held.ok_or(GraphError::Unresolved)
}

pub(super) fn names(studio: &Studio) -> Result<Vec<&str>, GraphError> {
    Ok(states(studio)?.iter().map(|state| &*state.name).collect())
}

pub(super) fn state(
    studio: &Studio,
    at: usize,
) -> Result<&visual::semantic::TreeState, GraphError> {
    states(studio)?.get(at).ok_or(GraphError::Unresolved)
}

#[test]
fn a_state_tree_is_made_in_its_panel_and_each_gesture_is_one_step() -> Result<(), GraphError> {
    use super::super::TreeMsg;
    use visual::semantic::{TreeField, TreeWhen};
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::StateTree))));
    // The panel opens with what is chosen.
    drop(studio.update(Message::Search(String::new())));
    assert_eq!(studio.dock, DockTab::StateTree);

    tree(&mut studio, TreeMsg::AddState);
    assert_eq!(studio.contents.tree.open, 1);
    set(&mut studio, TreeField::Name, "Idle");
    tree(&mut studio, TreeMsg::Open(0));
    tree(&mut studio, TreeMsg::AddState);
    set(&mut studio, TreeField::Name, "Move");
    tree(&mut studio, TreeMsg::AddRule);
    tree(&mut studio, TreeMsg::To(0, 1));
    set(&mut studio, TreeField::Value(0), "Arrived");
    tree(&mut studio, TreeMsg::AddTask("game"));
    set(&mut studio, TreeField::Task(0), "Walk");
    tree(&mut studio, TreeMsg::Optional(0));
    assert!(state(&studio, 2)?.is_optional(0), "Move can do without it");
    set(&mut studio, TreeField::Tags, "State.Moving");
    assert_eq!(names(&studio)?, ["Root", "Idle", "Move"]);
    let rule = state(&studio, 2)?
        .rules
        .first()
        .ok_or(GraphError::Unresolved)?;
    assert_eq!(
        (&rule.when, rule.to),
        (&TreeWhen::Event("Arrived".into()), 1)
    );

    // What is refused stays typed, beside the reason.
    set(&mut studio, TreeField::Tags, "not a tag");
    assert!(studio.declarations.error.is_some());
    let typed = Some((Typed::Field(TreeField::Tags), String::from("not a tag")));
    assert_eq!(studio.contents.tree.typed, typed);
    assert_eq!(state(&studio, 2)?.shown(TreeField::Tags), "State.Moving");

    // The chosen state moves up among its siblings, and rules follow them.
    tree(&mut studio, TreeMsg::Shift(true));
    assert_eq!(studio.contents.tree.open, 1);
    assert_eq!(names(&studio)?, ["Root", "Move", "Idle"]);
    let to = state(&studio, 1)?.rules.first().map(|rule| rule.to);
    assert_eq!(to, Some(2));
    drop(studio.update(Message::Undo));
    assert_eq!(names(&studio)?, ["Root", "Idle", "Move"]);

    // Deleting a state keeps the rules that led to it, which say it is gone,
    // and undo brings the state back under them.
    let to = |studio: &Studio, at| {
        let rule = state(studio, at)?.rules.first();
        Ok::<_, GraphError>(rule.map(|rule| rule.to))
    };
    tree(&mut studio, TreeMsg::Open(1));
    tree(&mut studio, TreeMsg::Remove);
    assert_eq!(studio.contents.tree.open, 0);
    assert_eq!(names(&studio)?, ["Root", "Move"]);
    assert_eq!(to(&studio, 1)?, Some(REMOVED));
    drop(studio.update(Message::Undo));
    assert_eq!(names(&studio)?.len(), 3);
    assert_eq!(to(&studio, 2)?, Some(1));
    Ok(())
}

#[test]
fn a_state_asks_the_other_systems_and_acts_on_them_from_the_panel() -> Result<(), GraphError> {
    use super::super::TreeMsg;
    use visual::semantic::{Act as Does, ActPart, AskPart, Check, TreeField, TreeTask};
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Dialogue))));
    let greeting = studio
        .declarations
        .selected()
        .ok_or(GraphError::Unresolved)?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::StateTree))));

    tree(&mut studio, TreeMsg::PickAsks("item"));
    set(&mut studio, TreeField::Asks(AskPart::Key), "2");
    set(&mut studio, TreeField::Asks(AskPart::Value), "3");
    tree(&mut studio, TreeMsg::AddTask("do"));
    tree(&mut studio, TreeMsg::PickAct(0, "give"));
    set(&mut studio, TreeField::Act(0, ActPart::Key), "1");
    set(&mut studio, TreeField::Act(0, ActPart::Count), "4");
    tree(&mut studio, TreeMsg::AddTask("talk"));
    tree(&mut studio, TreeMsg::Talk(1, greeting));
    let root = state(&studio, 0)?;
    let item = Check::Item {
        key: 2,
        at_least: 3,
    };
    assert_eq!(root.asks, item);
    let tasks = [
        TreeTask::Do(Does::GiveItem { key: 1, count: 4 }),
        TreeTask::Talk(Some(greeting)),
    ];
    assert_eq!(root.tasks, tasks);

    // An act that moves nothing cannot move none.
    set(&mut studio, TreeField::Act(0, ActPart::Count), "0");
    assert!(studio.declarations.error.is_some());
    drop(studio.update(Message::Undo));
    assert_eq!(state(&studio, 0)?.tasks.len(), 2);
    Ok(())
}

#[test]
fn a_query_is_edited_from_its_panel_and_run_by_a_state() -> Result<(), GraphError> {
    use super::super::{QueryMsg, TreeMsg};
    use visual::semantic::{Measure, QueryField, QueryGenerator, QueryPick, TestPart, TreeTask};
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Query))));
    assert_eq!(studio.dock, DockTab::Query);
    let query = studio
        .declarations
        .selected()
        .ok_or(GraphError::Unresolved)?;
    let ask = |studio: &mut Studio, message| {
        drop(studio.update(Message::Content(Msg::Query(message))));
    };
    ask(&mut studio, QueryMsg::Set(QueryField::Generator, "cone"));
    let radius = QueryField::Number(0);
    ask(&mut studio, QueryMsg::Type(radius, "8".into()));
    ask(&mut studio, QueryMsg::Commit(radius));
    ask(&mut studio, QueryMsg::AddTest("visible"));
    let from = QueryField::Test(1, TestPart::From);
    ask(&mut studio, QueryMsg::Set(from, "asker"));
    ask(&mut studio, QueryMsg::Shift(1, true));
    ask(&mut studio, QueryMsg::Set(QueryField::Pick, "top"));
    let held = studio.content().and_then(|held| held.query());
    let held = held.ok_or(GraphError::Unresolved)?.clone();
    assert!(matches!(
        held.generator,
        QueryGenerator::Cone { radius, .. } if radius.get() == 8.0
    ));
    let order: Vec<Measure> = held.tests.iter().map(|test| test.what).collect();
    assert_eq!(order, [Measure::Visible, Measure::Distance]);
    assert!(held.tests.first().is_some_and(|test| !test.from_target));
    assert_eq!(held.pick, QueryPick::Top(3));

    // A refused number stays typed, beside the reason.
    ask(&mut studio, QueryMsg::Type(radius, "-1".into()));
    ask(&mut studio, QueryMsg::Commit(radius));
    assert!(studio.declarations.error.is_some());
    assert_eq!(studio.contents.query.typed, Some((radius, "-1".into())));
    ask(&mut studio, QueryMsg::Remove(0));
    let left = studio.content().and_then(|held| held.query());
    assert_eq!(left.map(|held| held.tests.len()), Some(1));
    drop(studio.update(Message::Undo));
    let back = studio.content().and_then(|held| held.query());
    assert_eq!(back.map(|held| held.tests.len()), Some(2));

    drop(studio.update(Message::Declare(Act::Create(NewSymbol::StateTree))));
    tree(&mut studio, TreeMsg::AddTask("query"));
    tree(&mut studio, TreeMsg::Query(0, query));
    assert_eq!(
        state(&studio, 0)?.tasks,
        [TreeTask::Query(Some(query), None)]
    );
    Ok(())
}

#[test]
fn what_is_created_from_the_types_group_is_listed_there() -> Result<(), GraphError> {
    use crate::studio::symbols::Group;
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    let before = studio.declared_count(Group::Types).map(|count| count + 3);
    for kind in [NewSymbol::Dialogue, NewSymbol::StateTree, NewSymbol::Query] {
        drop(studio.update(Message::Declare(Act::Create(kind))));
    }
    assert_eq!(studio.declared_count(Group::Types), before);
    Ok(())
}

#[test]
fn a_query_says_the_order_it_runs_in() {
    let mut query = visual::semantic::Query {
        tests: Vec::new(),
        ..Default::default()
    };
    for word in ["path", "distance", "visible", "project", "free"] {
        assert_eq!(query.add_test(word), Ok(()));
    }
    assert_eq!(
        super::super::query::runs_as(&query),
        "Runs as: Distance (arithmetic, scores), then Visible (ray, filters), \
         then Path length (path, scores), then Project to navigation (barrier), \
         then Room (overlap, filters)."
    );
}

#[test]
fn a_condition_on_an_attribute_starts_at_the_first_one() -> Result<(), GraphError> {
    use super::super::TreeMsg;
    use visual::semantic::{AskPart, Check, TreeField};
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::StateTree))));
    let first = Check::Attribute {
        key: 1,
        at_least: 0,
    };
    tree(&mut studio, TreeMsg::PickAsks("attribute"));
    assert_eq!(state(&studio, 0)?.asks, first);
    // From the first row of another table too.
    tree(&mut studio, TreeMsg::PickAsks("item"));
    set(&mut studio, TreeField::Asks(AskPart::Key), "0");
    tree(&mut studio, TreeMsg::PickAsks("attribute"));
    assert_eq!(state(&studio, 0)?.asks, first);
    // What is typed is not changed for its writer: zero is refused and said.
    set(&mut studio, TreeField::Asks(AskPart::Key), "0");
    assert!(studio.declarations.error.is_some());
    assert_eq!(state(&studio, 0)?.asks, first);
    Ok(())
}

#[test]
fn a_rule_is_told_to_enter_an_active_state_again() -> Result<(), GraphError> {
    use super::super::TreeMsg;
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::StateTree))));
    tree(&mut studio, TreeMsg::AddRule);
    let enters = |studio: &Studio| {
        let root = state(studio, 0)?;
        Ok::<_, GraphError>(root.rules.first().is_some_and(|rule| rule.reselect))
    };
    assert!(!enters(&studio)?);
    tree(&mut studio, TreeMsg::Reselect(0, true));
    assert!(enters(&studio)?);
    Ok(())
}

#[test]
fn a_state_chooses_its_child_by_score_or_weight_from_the_panel() -> Result<(), GraphError> {
    use super::super::TreeMsg;
    use visual::semantic::{TreeField, TreePick, TreeScore, Weight};
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::StateTree))));
    drop(studio.update(Message::Search(String::new())));
    tree(&mut studio, TreeMsg::AddState);
    tree(&mut studio, TreeMsg::Open(0));
    tree(&mut studio, TreeMsg::PickChildren(TreePick::Weighted));
    tree(&mut studio, TreeMsg::Open(1));
    set(&mut studio, TreeField::Weight, "4");
    assert_eq!(state(&studio, 0)?.pick, TreePick::Weighted);
    assert_eq!(state(&studio, 1)?.weight, Weight(4));

    // Without a number variable there is nothing to score by; an attribute
    // counts its rows from one.
    tree(&mut studio, TreeMsg::PickScore("variable"));
    assert_eq!(state(&studio, 1)?.score, TreeScore::None);
    tree(&mut studio, TreeMsg::PickScore("attribute"));
    set(&mut studio, TreeField::Scored, "2");
    assert_eq!(state(&studio, 1)?.score, TreeScore::Attribute(2));
    tree(&mut studio, TreeMsg::AddVariable);
    tree(&mut studio, TreeMsg::PickScore("variable"));
    assert_eq!(state(&studio, 1)?.score, TreeScore::Variable(0));
    tree(&mut studio, TreeMsg::RemoveVariable(0));
    assert_eq!(state(&studio, 1)?.score, TreeScore::Variable(REMOVED));
    Ok(())
}

#[test]
fn a_state_runs_another_tree_and_binds_its_variables_from_the_panel() -> Result<(), GraphError> {
    use super::super::TreeMsg;
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::StateTree))));
    drop(studio.update(Message::Search(String::new())));
    tree(&mut studio, TreeMsg::AddVariable);
    let step = studio
        .content()
        .map(|held| held.id)
        .ok_or(GraphError::Unresolved)?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::StateTree))));
    drop(studio.update(Message::Search(String::new())));
    tree(&mut studio, TreeMsg::AddVariable);
    tree(&mut studio, TreeMsg::AddState);

    tree(&mut studio, TreeMsg::PickRuns(Some(step)));
    tree(&mut studio, TreeMsg::PickUse("value".into(), Some(0)));
    let link = state(&studio, 1)?
        .runs
        .clone()
        .ok_or(GraphError::Unresolved)?;
    assert_eq!((link.tree, link.of("value")), (step, Some(0)));
    // A state that runs a tree holds no states of its own.
    tree(&mut studio, TreeMsg::AddState);
    assert!(studio.declarations.error.is_some());
    assert_eq!(states(&studio)?.len(), 2);
    tree(&mut studio, TreeMsg::RemoveVariable(0));
    let link = state(&studio, 1)?
        .runs
        .clone()
        .ok_or(GraphError::Unresolved)?;
    assert_eq!(link.of("value"), Some(REMOVED));
    Ok(())
}

#[test]
fn a_value_of_the_game_is_set_up_from_the_panel_and_never_written() -> Result<(), GraphError> {
    use super::super::TreeMsg;
    use visual::semantic::{TreeValue, VariablePart};
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::StateTree))));
    tree(&mut studio, TreeMsg::AddVariable);
    tree(&mut studio, TreeMsg::PickKind(0, "ratio"));
    for (part, text) in [(VariablePart::Start, "1"), (VariablePart::Over, "2")] {
        tree(&mut studio, TreeMsg::TypeVariable(0, part, text.into()));
        tree(&mut studio, TreeMsg::CommitVariable(0, part));
    }
    let held = |studio: &Studio| {
        let tree = studio.content().and_then(|held| held.state_tree());
        tree.map(|tree| {
            (
                tree.variables.first().map(|held| held.start),
                tree.states.clone(),
            )
        })
    };
    let (start, _) = held(&studio).ok_or(GraphError::Unresolved)?;
    assert_eq!(start, Some(TreeValue::Ratio(1, 2)));
    tree(&mut studio, TreeMsg::AddWrite(0));
    let (_, states) = held(&studio).ok_or(GraphError::Unresolved)?;
    assert!(states.iter().all(|state| state.tasks.is_empty()));
    Ok(())
}

#[test]
fn an_actor_variable_is_aimed_at_from_the_panel() -> Result<(), GraphError> {
    use super::super::TreeMsg;
    use visual::semantic::{ActPart, TreeField, TreeScore, TreeTask, TreeValue};
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::StateTree))));
    for at in 0..2 {
        tree(&mut studio, TreeMsg::AddVariable);
        tree(&mut studio, TreeMsg::PickKind(at, "actor"));
    }
    tree(&mut studio, TreeMsg::AddAim(0));
    tree(&mut studio, TreeMsg::PickTarget(0, 1));
    set(&mut studio, TreeField::Act(0, ActPart::Key), "3");
    set(&mut studio, TreeField::Act(0, ActPart::Event), "2");
    let aimed = TreeTask::Aim {
        ability: 3,
        event: 2,
        target: 1,
    };
    assert_eq!(state(&studio, 0)?.tasks, [aimed]);
    // An actor is no number: nothing writes it and nothing is scored by it.
    tree(&mut studio, TreeMsg::AddWrite(0));
    assert_eq!(state(&studio, 0)?.tasks.len(), 1);
    tree(&mut studio, TreeMsg::PickScore("variable"));
    assert_eq!(state(&studio, 0)?.score, TreeScore::None);
    let kinds = studio.content().and_then(|held| held.state_tree());
    let kinds = kinds.and_then(|held| held.variables.first());
    assert_eq!(kinds.map(|held| held.start), Some(TreeValue::Actor));
    Ok(())
}

#[test]
fn rules_and_tasks_move_in_the_panel_in_one_step_each() -> Result<(), GraphError> {
    use super::super::TreeMsg;
    use visual::semantic::{TreeField, TreeWhen};
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::StateTree))));
    tree(&mut studio, TreeMsg::AddRule);
    tree(&mut studio, TreeMsg::AddRule);
    tree(&mut studio, TreeMsg::When(1, "succeeded"));
    tree(&mut studio, TreeMsg::AddTask("game"));
    tree(&mut studio, TreeMsg::AddTask("wait"));
    tree(&mut studio, TreeMsg::Optional(0));
    let before = state(&studio, 0)?.clone();

    set(&mut studio, TreeField::Task(0), "Walk");
    // What is typed about a place is applied there before the place moves, as a
    // step of its own, and does not follow to what takes it.
    let part = TreeField::Task(0);
    tree(&mut studio, TreeMsg::Type(part, String::from("Run")));
    tree(&mut studio, TreeMsg::ShiftTask(0, false));
    assert_eq!(studio.contents.tree.typed, None);
    drop(studio.update(Message::Undo));
    let walked = state(&studio, 0)?.clone();
    assert_eq!(walked.shown(part), "Run");
    drop(studio.update(Message::Redo));
    let moved = state(&studio, 0)?;
    assert_eq!(moved.tasks.first(), walked.tasks.get(1));
    assert_eq!(moved.task_ids.first(), walked.task_ids.get(1));
    assert!(moved.is_optional(1) && !moved.is_optional(0));
    drop(studio.update(Message::Undo));
    assert_eq!(state(&studio, 0)?, &walked);

    tree(&mut studio, TreeMsg::ShiftRule(1, true));
    let moved = state(&studio, 0)?;
    let first = moved.rules.first().ok_or(GraphError::Unresolved)?;
    assert_eq!(first.when, TreeWhen::Succeeded);
    assert_eq!(Some(first.id), before.rules.get(1).map(|rule| rule.id));
    drop(studio.update(Message::Undo));
    assert_eq!(state(&studio, 0)?, &walked);
    Ok(())
}
