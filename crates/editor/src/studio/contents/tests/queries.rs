//! Spatial queries authored from their panel.

use super::super::Msg;
use super::trees::{state, tree};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::{DockTab, Message, Studio};
use visual::graph::GraphError;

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
    // Asking again is a choice of the same task, and picking its query keeps it.
    tree(&mut studio, TreeMsg::PickWatching(0, true));
    tree(&mut studio, TreeMsg::Query(0, query));
    assert!(matches!(
        state(&studio, 0)?.tasks.as_slice(),
        [TreeTask::Watch(watch)] if watch.query == Some(query) && watch.seen.is_none()
    ));
    tree(&mut studio, TreeMsg::PickWatching(0, false));
    assert_eq!(
        state(&studio, 0)?.tasks,
        [TreeTask::Query(Some(query), None)]
    );
    Ok(())
}

#[test]
fn a_field_bound_to_a_cell_shows_the_cell() -> Result<(), GraphError> {
    use super::super::QueryMsg;
    use visual::semantic::QueryField;
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Query))));
    let radius = QueryField::Number(0);
    for message in [
        QueryMsg::Type(radius, "@Motion.Basic.range".into()),
        QueryMsg::Commit(radius),
    ] {
        drop(studio.update(Message::Content(Msg::Query(message))));
    }
    let held = studio.content().and_then(|held| held.query());
    let held = held.ok_or(GraphError::Unresolved)?;
    let shown = studio.contents.query.text(held, radius, "6".into());
    assert_eq!(shown, "@Motion.Basic.range");
    Ok(())
}

#[test]
fn a_query_says_the_order_it_runs_in() {
    let mut query = visual::semantic::Query {
        bound: Vec::new(),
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
