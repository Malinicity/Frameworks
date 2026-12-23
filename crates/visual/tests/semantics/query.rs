//! A spatial query is kept whole, checked and edited like the other content,
//! and a state of a tree may run one.

use super::support::{Fixture, Made, Outcome};
use visual::authoring::Refactor;
use visual::document::{decode, encode};
use visual::graph::SymbolId;
use visual::semantic::{
    ContentError, Held, Measure, Query, QueryField, QueryGenerator, QueryPick, QueryTest,
    StateTree, TestPart, TreeTask,
};

#[test]
fn a_query_round_trips_and_a_state_runs_it() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = fixture.declare(&Refactor::CreateQuery)?;
    let mut query = Query::default();
    query
        .set(QueryField::Generator, "around")
        .map_err(ContentError::message)?;
    query
        .set(QueryField::Number(0), "1.5")
        .map_err(ContentError::message)?;
    query
        .set(QueryField::Number(1), "6")
        .map_err(ContentError::message)?;
    query.add_test("visible").map_err(ContentError::message)?;
    query.add_test("project").map_err(ContentError::message)?;
    query
        .set(QueryField::Test(0, TestPart::High), "8")
        .map_err(ContentError::message)?;
    query
        .set(QueryField::Test(0, TestPart::Curve), "inverse")
        .map_err(ContentError::message)?;
    query
        .set(QueryField::Pick, "top")
        .map_err(ContentError::message)?;
    query
        .set(QueryField::Amount, "3")
        .map_err(ContentError::message)?;
    query.shift_test(2, true).map_err(ContentError::message)?;
    assert!(matches!(
        query.generator,
        QueryGenerator::Around { per_target: 6, .. }
    ));
    assert_eq!(query.pick, QueryPick::Top(3));
    let order: Vec<Measure> = query.tests.iter().map(|test| test.what).collect();
    assert_eq!(
        order,
        [Measure::Distance, Measure::Project, Measure::Visible]
    );
    let what = Box::new(Held::Query(query.clone()));
    fixture.plan_commit(&Refactor::SetContent { id, what })?;

    let tree = fixture.declare(&Refactor::CreateStateTree)?;
    let mut held = StateTree::new();
    held.states
        .first_mut()
        .ok_or("no root")?
        .tasks
        .push(TreeTask::Query(Some(id), None));
    let what = Box::new(Held::StateTree(held));
    fixture.plan_commit(&Refactor::SetContent { id: tree, what })?;

    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    let read = decode(&text).map_err(|_| "the document did not decode")?;
    assert_eq!(read, data);
    let used = read.symbols.contents.iter();
    let mut users = used.filter(|content| content.mentions(id));
    assert!(users.next().is_some());
    Ok(())
}

#[test]
fn a_query_that_cannot_run_is_refused() -> Outcome {
    let broken = |edit: fn(&mut Query)| {
        let mut query = Query::default();
        edit(&mut query);
        query.admit()
    };
    let too_many = broken(|query| {
        let _ = query.set(QueryField::Number(1), "300");
    });
    assert_eq!(too_many, Ok(()), "a refused edit changes nothing");
    let flat = broken(|query| {
        query.volume = false;
        query.tests.push(QueryTest::new(Measure::Height));
    });
    assert_eq!(flat, Err(ContentError::QueryTest));
    let buried = broken(|query| {
        query.tests.push(QueryTest::new(Measure::Visible));
        let low = visual::graph::Float::new(-1.0);
        if let (Some(test), Some(low)) = (query.tests.last_mut(), low) {
            test.low = low;
        }
    });
    assert_eq!(buried, Err(ContentError::QueryTest));
    let none = broken(|query| query.pick = QueryPick::Top(0));
    assert_eq!(none, Err(ContentError::QueryPick));
    let empty = broken(|query| {
        query.generator = QueryGenerator::Grid {
            spacing: visual::graph::Float::default(),
            half: 1,
        };
    });
    assert_eq!(empty, Err(ContentError::QueryPoints));
    let mut query = Query::default();
    assert!(query.set(QueryField::Number(1), "300").is_err());
    assert_eq!(query, Query::default());
    Ok(())
}

#[test]
fn the_cheap_tests_run_first_and_a_projection_is_a_barrier() -> Outcome {
    let mut query = Query {
        tests: Vec::new(),
        ..Query::default()
    };
    for word in ["path", "distance", "visible", "project", "free", "height"] {
        query.add_test(word).map_err(ContentError::message)?;
    }
    let runs: Vec<(Measure, u8)> = query
        .effective()
        .map(|(test, class)| (test.what, class))
        .collect();
    assert_eq!(
        runs,
        [
            (Measure::Distance, 0),
            (Measure::Visible, 2),
            (Measure::Path, 3),
            (Measure::Project, 0),
            (Measure::Height, 0),
            (Measure::Free, 1),
        ]
    );
    Ok(())
}

fn query_of(fixture: &Fixture, id: SymbolId) -> Made<Query> {
    let symbols = fixture.authoring.symbols();
    let held = symbols.content(id).and_then(|held| held.query());
    Ok(held.ok_or("no query")?.clone())
}

fn keep(fixture: &mut Fixture, id: SymbolId, what: Query) -> Outcome {
    let what = Box::new(Held::Query(what));
    fixture.plan_commit(&Refactor::SetContent { id, what })?;
    Ok(())
}

fn written(fixture: &Fixture) -> Made<String> {
    let data = fixture.snapshot()?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    assert_eq!(decode(&text).map_err(|_| "no decode")?, data);
    Ok(text)
}

fn ids(query: &Query) -> Vec<u32> {
    query.tests.iter().map(|test| test.id).collect()
}

#[test]
fn every_test_of_a_query_keeps_an_identity_that_is_never_given_again() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = fixture.declare(&Refactor::CreateQuery)?;
    let mut held = query_of(&fixture, id)?;
    assert_eq!((held.issued, ids(&held)), (1, vec![1]));
    held.add_test("visible").map_err(ContentError::message)?;
    keep(&mut fixture, id, held)?;

    // Places say it all, so nothing more is written than before.
    let plain = written(&fixture)?;
    assert!(plain.starts_with("frameworks-document 12\n"), "{plain}");
    assert!(!plain.contains("\nids "), "{plain}");

    // Reorder and edit: the same test is the same identity.
    let mut moved = query_of(&fixture, id)?;
    moved.shift_test(1, true).map_err(ContentError::message)?;
    moved
        .set(QueryField::Test(1, TestPart::Weight), "2")
        .map_err(ContentError::message)?;
    keep(&mut fixture, id, moved)?;
    let moved = query_of(&fixture, id)?;
    assert_eq!(ids(&moved), [2, 1]);
    assert!(moved.renumbered());

    // What is removed leaves its identity spent.
    let mut less = moved;
    less.remove_test(0).map_err(ContentError::message)?;
    keep(&mut fixture, id, less)?;
    let mut more = query_of(&fixture, id)?;
    more.add_test("height").map_err(ContentError::message)?;
    keep(&mut fixture, id, more)?;
    let more = query_of(&fixture, id)?;
    assert_eq!((more.issued, ids(&more)), (3, vec![1, 3]));

    // A copy that lost count cannot take the counter back.
    let mut stale = more.clone();
    stale.issued = 0;
    stale.tests.push(QueryTest::new(Measure::Free));
    keep(&mut fixture, id, stale)?;
    let last = query_of(&fixture, id)?;
    assert_eq!((last.issued, ids(&last)), (4, vec![1, 3, 4]));

    let text = written(&fixture)?;
    assert!(text.starts_with("frameworks-document 13\n"), "{text}");
    assert!(text.contains("\nids 4 1 3 4\n"), "{text}");
    let older = text.replacen("frameworks-document 13", "frameworks-document 12", 1);
    assert!(decode(&older).is_err(), "identities under an older header");
    for wrong in ["ids 3 1 3 4", "ids 4 1 3 3", "ids 4 1 3", "ids 4 1 3 4 5"] {
        let text = text.replacen("ids 4 1 3 4", wrong, 1);
        assert!(decode(&text).is_err(), "{wrong}");
    }

    let mut repeated = last.clone();
    repeated.tests.iter_mut().for_each(|test| test.id = 1);
    assert_eq!(repeated.admit(), Err(ContentError::QueryId));
    let mut unissued = last.clone();
    unissued.issued = 3;
    assert_eq!(unissued.admit(), Err(ContentError::QueryId));
    let mut spent = last;
    spent.issued = u32::MAX;
    spent.add_test("distance").map_err(ContentError::message)?;
    assert!(!spent.number());
    let what = Box::new(Held::Query(spent));
    assert!(fixture.plan(&Refactor::SetContent { id, what }).is_err());
    Ok(())
}
