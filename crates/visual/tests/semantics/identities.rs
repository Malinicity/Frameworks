//! A candidate that is older than the open document does not take back the
//! identities the document has already assigned.

use crate::support::{Fixture, Made, Outcome};
use visual::authoring::Refactor;
use visual::document::DocumentData;
use visual::graph::{Counters, Kind, Pin};

fn counters(fixture: &Fixture) -> Made<Counters> {
    let session = fixture.authoring.session(fixture.main);
    Ok(session.ok_or("no graph")?.counters())
}

fn adopt(fixture: &mut Fixture, candidate: &DocumentData) -> Outcome {
    fixture.plan_commit(&Refactor::Adopt(Box::new(candidate.clone())))?;
    Ok(())
}

#[test]
fn a_node_identity_is_not_assigned_again() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.place(Kind::Print)?;
    let older = fixture.snapshot()?;
    fixture.place(Kind::Print)?;
    let last = fixture.place(Kind::Print)?;
    adopt(&mut fixture, &older)?;
    assert_eq!(fixture.nodes(), 1);
    let next = fixture.place(Kind::Print)?;
    assert!(next.number() > last.number());
    Ok(())
}

#[test]
fn a_connection_identity_is_not_assigned_again() -> Outcome {
    let mut fixture = Fixture::new()?;
    let first = fixture.place(Kind::Print)?;
    let second = fixture.place(Kind::Print)?;
    let older = fixture.snapshot()?;
    fixture.connect((first, Pin::Next), (second, Pin::Enter))?;
    let used = counters(&fixture)?.edges;
    adopt(&mut fixture, &older)?;
    assert_eq!(fixture.links(), 0);
    fixture.connect((first, Pin::Next), (second, Pin::Enter))?;
    assert!(counters(&fixture)?.edges > used);
    Ok(())
}

#[test]
fn a_frame_counter_is_not_lowered() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.place(Kind::Print)?;
    let older = fixture.snapshot()?;
    let mut newer = older.clone();
    newer
        .graphs
        .first_mut()
        .ok_or("no graph")?
        .data
        .counters
        .frames = 5;
    adopt(&mut fixture, &newer)?;
    adopt(&mut fixture, &older)?;
    assert_eq!(counters(&fixture)?.frames, 5);
    Ok(())
}

#[test]
fn undoing_an_adoption_keeps_what_the_adopted_graph_assigned() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.place(Kind::Print)?;
    let mut ahead = fixture.snapshot()?;
    let graph = ahead.graphs.first_mut().ok_or("no graph")?;
    graph.data.counters.nodes = 6;
    adopt(&mut fixture, &ahead)?;
    let assigned = fixture.place(Kind::Print)?;
    assert_eq!(assigned.number(), 6);
    fixture.undo()?;
    fixture.undo()?;
    let next = fixture.place(Kind::Print)?;
    assert!(next.number() > assigned.number());
    Ok(())
}

#[test]
fn redoing_an_adoption_keeps_what_was_assigned_before_it() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.place(Kind::Print)?;
    let older = fixture.snapshot()?;
    fixture.place(Kind::Print)?;
    adopt(&mut fixture, &older)?;
    fixture.undo()?;
    fixture.redo()?;
    assert_eq!(counters(&fixture)?.nodes, 2);
    let next = fixture.place(Kind::Print)?;
    assert_eq!(next.number(), 2);
    Ok(())
}

#[test]
fn a_graph_that_returns_by_adoption_keeps_its_counters() -> Outcome {
    let mut fixture = Fixture::new()?;
    let graph = fixture.authoring.create_graph("Extra");
    let graph = graph.map_err(|error| error.message())?;
    fixture.place_in(graph, Kind::Print, 0)?;
    let older = fixture.snapshot()?;
    fixture.place_in(graph, Kind::Print, 40)?;
    let last = fixture.place_in(graph, Kind::Print, 80)?;
    let mut without = fixture.snapshot()?;
    without.graphs.retain(|named| named.id != graph);
    adopt(&mut fixture, &without)?;
    let mut back = older;
    back.next_graph = fixture.snapshot()?.next_graph;
    adopt(&mut fixture, &back)?;
    let next = fixture.place_in(graph, Kind::Print, 120)?;
    assert!(next.number() > last.number());
    Ok(())
}
