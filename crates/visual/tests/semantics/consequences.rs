//! What a merge takes away beyond what either side asked for, and what it must
//! not take away at all.

use crate::support::{Fixture, Made, Outcome};
use visual::authoring::Authoring;
use visual::document::{DocumentData, Loss, MergeError, Proposal, Reason, Side, Subject};
use visual::graph::{Edit, FrameRect, GraphError, Kind, NodeId, Pin, Position};

/// Two event roots and a node both can lead to; only the first leads there.
struct Start {
    base: DocumentData,
    first: NodeId,
    second: NodeId,
    join: NodeId,
}

fn start() -> Made<Start> {
    let mut fixture = Fixture::new()?;
    let first = fixture.place(Kind::Damage)?;
    let second = fixture.place(Kind::Damage)?;
    let join = fixture.place(Kind::Death)?;
    fixture.connect((first, Pin::Next), (join, Pin::Enter))?;
    Ok(Start {
        base: fixture.snapshot()?,
        first,
        second,
        join,
    })
}

fn version(
    data: &DocumentData,
    change: impl FnOnce(&mut Fixture) -> Outcome,
) -> Made<DocumentData> {
    let mut fixture = Fixture::new()?;
    let restored = Authoring::restore(data);
    fixture.authoring = restored.map_err(|error| error.message())?;
    change(&mut fixture)?;
    fixture.snapshot()
}

fn edited(data: &DocumentData, edit: Edit) -> Made<DocumentData> {
    version(data, |fixture| {
        Ok(fixture.edit(edit).map_err(GraphError::message)?)
    })
}

fn proposal(base: &DocumentData, local: &DocumentData, external: &DocumentData) -> Made<Proposal> {
    let proposal = Proposal::new(base, local, external);
    Ok(proposal.map_err(MergeError::message)?)
}

fn links(data: &DocumentData) -> Vec<(usize, usize)> {
    let edges = data.graphs.iter().flat_map(|graph| &graph.data.edges);
    let mut links: Vec<_> = edges.map(|edge| (edge.from.0, edge.to.0)).collect();
    links.sort_unstable();
    links
}

fn connect(from: NodeId, to: NodeId) -> Edit {
    let fixture = |node, pin| visual::graph::Endpoint { node, pin };
    Edit::Connect(fixture(from, Pin::Next), fixture(to, Pin::Enter))
}

#[test]
fn a_predecessor_added_outside_joins_the_one_already_there() -> Outcome {
    let s = start()?;
    let external = edited(&s.base, connect(s.second, s.join))?;
    let proposal = proposal(&s.base, &s.base, &external)?;
    assert!(proposal.conflicts().is_empty());
    let merged = proposal.resolve(&[]).map_err(MergeError::message)?;
    let join = s.join.number();
    assert_eq!(
        links(&merged),
        [(s.first.number(), join), (s.second.number(), join)]
    );
    Ok(())
}

#[test]
fn one_output_sent_to_two_places_is_a_conflict() -> Outcome {
    let s = start()?;
    let mut base = s.base.clone();
    let mut spare = 0;
    base = version(&base, |fixture| {
        spare = fixture.place(Kind::Death)?.number();
        Ok(())
    })?;
    let session = Authoring::restore(&base).map_err(|error| error.message())?;
    let graph = session
        .session(visual::document::GraphId::new(0))
        .ok_or("no graph")?;
    let other = graph
        .graph()
        .nodes()
        .find(|node| node.id().number() == spare);
    let other = other.ok_or("no spare node")?.id();
    let local = edited(&base, connect(s.second, s.join))?;
    let external = edited(&base, connect(s.second, other))?;
    let proposal = proposal(&base, &local, &external)?;
    assert_eq!(proposal.conflicts().len(), 1);
    let merged = proposal
        .resolve(&[Side::External])
        .map_err(MergeError::message)?;
    assert_eq!(
        links(&merged),
        [
            (s.first.number(), s.join.number()),
            (s.second.number(), spare)
        ]
    );
    Ok(())
}

#[test]
fn moving_a_node_the_other_side_deleted_is_a_conflict_about_the_node() -> Outcome {
    let s = start()?;
    let local = edited(&s.base, Edit::Delete(s.second))?;
    let external = edited(&s.base, Edit::Move(s.second, Position::new(700, 70)))?;
    let proposal = proposal(&s.base, &local, &external)?;
    let [conflict] = proposal.conflicts() else {
        return Err("expected one conflict".into());
    };
    assert!(matches!(conflict.subject, Subject::Node(_, id) if id == s.second.number()));
    assert_eq!(conflict.reason, Reason::DeletedAndChanged);
    let kept = proposal
        .resolve(&[Side::External])
        .map_err(MergeError::message)?;
    let graph = kept.graphs.first().ok_or("no graph")?;
    let node = graph
        .data
        .nodes
        .iter()
        .find(|node| node.id == s.second.number());
    assert_eq!(node.map(|node| node.position), Some(Position::new(700, 70)));
    Ok(())
}

#[test]
fn keeping_a_deletion_names_the_connection_it_takes_with_it() -> Outcome {
    let s = start()?;
    let base = edited(&s.base, Edit::Delete(s.first))?;
    let local = edited(&base, Edit::Delete(s.join))?;
    let external = edited(&base, connect(s.second, s.join))?;
    let proposal = proposal(&base, &local, &external)?;
    let [conflict] = proposal.conflicts() else {
        return Err("expected one conflict".into());
    };
    assert_eq!(conflict.reason, Reason::DeletedAndUsed);
    let lost = proposal
        .consequences(&[Side::Local])
        .map_err(MergeError::message)?;
    let [only] = lost.as_slice() else {
        return Err("expected the incoming connection to be named".into());
    };
    assert!(
        matches!(only, Loss::Content(Subject::Output(_, id, Pin::Next)) if *id == s.second.number())
    );
    let kept = proposal
        .consequences(&[Side::External])
        .map_err(MergeError::message)?;
    assert!(kept.is_empty());
    Ok(())
}

#[test]
fn keeping_the_deletion_of_a_graph_names_what_was_added_to_it() -> Outcome {
    let mut fixture = Fixture::new()?;
    let graph = fixture.authoring.create_graph("Other");
    let graph = graph.map_err(|error| error.message())?;
    let base = fixture.snapshot()?;
    let local = version(&base, |f| {
        let deleted = f.authoring.delete_graph(graph);
        Ok(deleted.map_err(|error| error.message())?)
    })?;
    let external = version(&base, |f| {
        f.place_in(graph, Kind::Print, 40)?;
        Ok(())
    })?;
    let proposal = proposal(&base, &local, &external)?;
    let sides = Vec::from_iter(proposal.conflicts().iter().map(|_| Side::Local));
    let lost = proposal.consequences(&sides).map_err(MergeError::message)?;
    assert_eq!(lost, [Loss::Content(Subject::Node(graph, 0))]);
    Ok(())
}

#[test]
fn a_merge_that_only_takes_changes_has_no_consequences() -> Outcome {
    let s = start()?;
    let external = edited(&s.base, Edit::Delete(s.second))?;
    let proposal = proposal(&s.base, &s.base, &external)?;
    let lost = proposal.consequences(&[]).map_err(MergeError::message)?;
    assert!(lost.is_empty());
    Ok(())
}

#[test]
fn a_frame_that_stays_names_the_node_it_stops_grouping() -> Outcome {
    let s = start()?;
    let local = version(&s.base, |f| {
        let session = f.authoring.session(f.main).ok_or("no graph")?;
        let revision = session.revision();
        let rect = FrameRect::new(Position::new(0, 0), 400, 300).map_err(GraphError::message)?;
        let graph = f.authoring.edit(f.main);
        let framed = graph.add_frame(revision, "Endings", rect, &[s.second, s.join]);
        framed.map_err(GraphError::message)?;
        Ok(())
    })?;
    let external = edited(&s.base, Edit::Delete(s.second))?;
    let proposal = proposal(&s.base, &local, &external)?;
    assert!(proposal.conflicts().is_empty());
    let lost = proposal.consequences(&[]).map_err(MergeError::message)?;
    let [Loss::Membership { frame, node, .. }] = lost.as_slice() else {
        return Err("expected the membership to be named".into());
    };
    assert_eq!(*node, s.second.number());
    let merged = proposal.resolve(&[]).map_err(MergeError::message)?;
    let graph = merged.graphs.first().ok_or("no graph")?;
    let kept = graph.data.frames.iter().find(|held| held.id == *frame);
    assert_eq!(
        kept.map(|held| held.members.as_slice()),
        Some([s.join.number()].as_slice())
    );
    Ok(())
}

#[test]
fn keeping_the_deletion_of_a_graph_names_the_connections_added_to_it() -> Outcome {
    let mut fixture = Fixture::new()?;
    let graph = fixture.authoring.create_graph("Other");
    let graph = graph.map_err(|error| error.message())?;
    let base = fixture.snapshot()?;
    let local = version(&base, |f| {
        let deleted = f.authoring.delete_graph(graph);
        Ok(deleted.map_err(|error| error.message())?)
    })?;
    let external = version(&base, |f| {
        let first = f.place_in(graph, Kind::Damage, 40)?;
        let second = f.place_in(graph, Kind::Death, 400)?;
        f.connect_in(graph, (first, Pin::Next), (second, Pin::Enter))
    })?;
    let proposal = proposal(&base, &local, &external)?;
    let sides = Vec::from_iter(proposal.conflicts().iter().map(|_| Side::Local));
    let lost = proposal.consequences(&sides).map_err(MergeError::message)?;
    assert_eq!(
        lost,
        [
            Loss::Content(Subject::Node(graph, 0)),
            Loss::Content(Subject::Node(graph, 1)),
            Loss::Content(Subject::Output(graph, 0, Pin::Next)),
        ]
    );
    Ok(())
}
