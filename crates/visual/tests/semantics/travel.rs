//! Undo and redo of steps that add, remove and replace whole graphs.

use crate::support::{Fixture, Made, Outcome};
use visual::authoring::Refactor;
use visual::document::{DocumentData, GraphId, NamedGraph};
use visual::graph::{Edit, GraphData, GraphError, Kind, Position, Revision};

fn named(id: u32, name: &str) -> NamedGraph {
    NamedGraph {
        id: GraphId::new(id),
        name: name.into(),
        data: GraphData::default(),
    }
}

fn adopt(fixture: &mut Fixture, change: impl FnOnce(&mut DocumentData)) -> Outcome {
    let mut merged = fixture.snapshot()?;
    change(&mut merged);
    fixture.plan_commit(&Refactor::Adopt(Box::new(merged)))?;
    Ok(())
}

/// Undo and redo the newest step twice, comparing the whole document.
fn round_trips(fixture: &mut Fixture, before: &DocumentData) -> Outcome {
    let after = fixture.snapshot()?;
    for _ in 0..2 {
        fixture.undo()?;
        assert_eq!(fixture.snapshot()?.graphs, before.graphs);
        fixture.redo()?;
        assert_eq!(fixture.snapshot()?.graphs, after.graphs);
    }
    Ok(())
}

fn four() -> Made<Fixture> {
    let mut fixture = Fixture::new()?;
    adopt(&mut fixture, |data| {
        data.graphs.push(named(1, "One"));
        data.next_graph = 2;
    })?;
    adopt(&mut fixture, |data| {
        data.graphs.push(named(2, "Two"));
        data.next_graph = 3;
    })?;
    adopt(&mut fixture, |data| {
        data.graphs.push(named(3, "Three"));
        data.next_graph = 4;
    })?;
    Ok(fixture)
}

#[test]
fn a_step_that_appends_two_graphs_can_be_undone() -> Outcome {
    let mut fixture = Fixture::new()?;
    let before = fixture.snapshot()?;
    adopt(&mut fixture, |data| {
        data.graphs.push(named(1, "One"));
        data.graphs.push(named(2, "Two"));
        data.next_graph = 3;
    })?;
    round_trips(&mut fixture, &before)
}

#[test]
fn a_step_that_inserts_graphs_between_others_keeps_their_order() -> Outcome {
    let mut fixture = four()?;
    let before = fixture.snapshot()?;
    adopt(&mut fixture, |data| {
        data.graphs.insert(1, named(4, "Four"));
        data.graphs.insert(3, named(5, "Five"));
        data.graphs.push(named(6, "Six"));
        data.next_graph = 7;
    })?;
    round_trips(&mut fixture, &before)
}

#[test]
fn a_step_that_removes_graphs_from_several_places_keeps_their_order() -> Outcome {
    let mut fixture = four()?;
    let before = fixture.snapshot()?;
    adopt(&mut fixture, |data| {
        data.graphs
            .retain(|graph| graph.id == GraphId::new(1) || graph.id == GraphId::new(3));
    })?;
    round_trips(&mut fixture, &before)
}

#[test]
fn a_step_that_replaces_two_graphs_and_adds_one_can_be_undone() -> Outcome {
    let mut fixture = four()?;
    let before = fixture.snapshot()?;
    adopt(&mut fixture, |data| {
        let mut names = data.graphs.iter_mut().skip(2);
        if let Some(graph) = names.next() {
            graph.name = "Second".into();
        }
        if let Some(graph) = names.next() {
            graph.name = "Third".into();
        }
        data.graphs.push(named(4, "Four"));
        data.next_graph = 5;
    })?;
    round_trips(&mut fixture, &before)
}

fn revision(fixture: &Fixture) -> Made<Revision> {
    let session = fixture.authoring.session(fixture.main);
    Ok(session.ok_or("no graph")?.revision())
}

fn late_edit(fixture: &mut Fixture, seen: Revision) -> Result<(), GraphError> {
    let edit = Edit::Add(Kind::Death, Position::new(9, 9));
    let main = fixture.main;
    fixture.authoring.edit(main).apply(seen, edit).map(drop)
}

#[test]
fn an_edit_addressed_to_a_graph_that_was_replaced_is_refused() -> Outcome {
    let mut fixture = Fixture::new()?;
    let seen = revision(&fixture)?;
    adopt(&mut fixture, |data| {
        if let Some(graph) = data.graphs.first_mut() {
            graph.name = "Replaced".into();
        }
    })?;
    assert_eq!(
        late_edit(&mut fixture, seen),
        Err(GraphError::StaleRevision)
    );
    Ok(())
}

#[test]
fn an_edit_addressed_to_the_replacement_is_refused_after_undo_and_redo() -> Outcome {
    let mut fixture = Fixture::new()?;
    adopt(&mut fixture, |data| {
        if let Some(graph) = data.graphs.first_mut() {
            graph.name = "Replaced".into();
        }
    })?;
    let replacement = revision(&fixture)?;
    fixture.undo()?;
    assert_eq!(
        late_edit(&mut fixture, replacement),
        Err(GraphError::StaleRevision)
    );
    let original = revision(&fixture)?;
    fixture.redo()?;
    assert_eq!(
        late_edit(&mut fixture, original),
        Err(GraphError::StaleRevision)
    );
    Ok(())
}
