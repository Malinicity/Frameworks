//! What a copied selection takes with it besides its nodes.

use crate::support::{Fixture, Made, Outcome};
use visual::authoring::{Extraction, Refactor};
use visual::graph::{Edit, Fragment, FrameRect, GraphError, Kind, NodeId, Position};

/// Two nodes inside one comment frame, and a third outside it.
fn framed() -> Made<(Fixture, [NodeId; 3])> {
    let mut fixture = Fixture::new()?;
    let first = fixture.place(Kind::Constant)?;
    let second = fixture.place(Kind::Constant)?;
    let outside = fixture.place(Kind::Constant)?;
    let rect = FrameRect::new(Position::new(-20, -40), 500, 300);
    let rect = rect.map_err(GraphError::message)?;
    let session = fixture.authoring.session(fixture.main).ok_or("no graph")?;
    let revision = session.revision();
    let editing = fixture.authoring.edit(fixture.main);
    let added = editing.add_frame(revision, "Damage maths", rect, &[first, second]);
    added.map_err(GraphError::message)?;
    Ok((fixture, [first, second, outside]))
}

fn paste(fixture: &mut Fixture, nodes: &[NodeId]) -> Made<Vec<NodeId>> {
    let session = fixture.authoring.session(fixture.main).ok_or("no graph")?;
    let fragment = Fragment::capture(session.graph(), nodes);
    let fragment = fragment.map_err(GraphError::message)?;
    let origin = fixture.authoring.id();
    let main = fixture.main;
    let pasted = fixture
        .authoring
        .paste(main, origin, &fragment, Position::new(900, 600));
    Ok(pasted.map_err(GraphError::message)?)
}

fn frames(fixture: &Fixture) -> usize {
    let session = fixture.authoring.session(fixture.main);
    session.map_or(0, |session| session.graph().frames().count())
}

#[test]
fn a_frame_whose_members_are_all_copied_is_copied_with_them() -> Outcome {
    let (mut fixture, [first, second, _]) = framed()?;
    let pasted = paste(&mut fixture, &[first, second])?;
    assert_eq!(frames(&fixture), 2);
    let session = fixture.authoring.session(fixture.main).ok_or("no graph")?;
    let copy = session.graph().frames().last().ok_or("no copy")?;
    assert_eq!(copy.title(), "Damage maths");
    assert!(pasted.iter().all(|id| copy.has_member(*id)));
    assert!(!copy.has_member(first));
    Ok(())
}

#[test]
fn the_copied_frame_keeps_its_place_around_the_copied_nodes() -> Outcome {
    let (mut fixture, [first, second, _]) = framed()?;
    paste(&mut fixture, &[first, second])?;
    let session = fixture.authoring.session(fixture.main).ok_or("no graph")?;
    let copy = session.graph().frames().last().ok_or("no copy")?;
    assert_eq!(copy.rect().position(), Position::new(880, 560));
    assert_eq!((copy.rect().width(), copy.rect().height()), (500, 300));
    Ok(())
}

#[test]
fn a_frame_that_is_only_partly_copied_stays_behind() -> Outcome {
    let (mut fixture, [first, _, outside]) = framed()?;
    paste(&mut fixture, &[first, outside])?;
    assert_eq!(frames(&fixture), 1);
    Ok(())
}

#[test]
fn one_undo_removes_the_nodes_and_their_frame() -> Outcome {
    let (mut fixture, [first, second, _]) = framed()?;
    paste(&mut fixture, &[first, second])?;
    fixture.undo()?;
    assert_eq!((fixture.nodes(), frames(&fixture)), (3, 1));
    fixture.redo()?;
    assert_eq!((fixture.nodes(), frames(&fixture)), (5, 2));
    Ok(())
}

#[test]
fn a_pasted_collapsed_node_has_a_body_of_its_own() -> Outcome {
    let mut fixture = Fixture::new()?;
    let print = fixture.place(Kind::Print)?;
    fixture.plan_commit(&Refactor::Extract {
        graph: fixture.main,
        nodes: Vec::from([print]),
        into: Extraction::Collapse,
    })?;
    let session = fixture.authoring.session(fixture.main).ok_or("no graph")?;
    let original = session
        .graph()
        .nodes()
        .find(|node| matches!(node.kind(), Kind::Expand(_)));
    let original = original.map(|node| (node.id(), node.kind()));
    let (id, kind) = original.ok_or("nothing was collapsed")?;
    let pasted = paste(&mut fixture, &[id])?;
    let session = fixture.authoring.session(fixture.main).ok_or("no graph")?;
    let copy = pasted.first().and_then(|id| session.graph().node(*id));
    let copied = copy.map(|node| node.kind()).ok_or("nothing was pasted")?;
    assert!(matches!(copied, Kind::Expand(_)));
    assert_ne!(copied, kind);
    let symbols = fixture.authoring.symbols();
    let body = |kind: Kind| kind.symbol().and_then(|id| symbols.expansion(id));
    let first = body(kind).ok_or("the original lost its body")?.graph;
    let second = body(copied).ok_or("the copy has no body")?.graph;
    assert_ne!(first, second);
    assert_eq!(fixture.nodes_in(second), fixture.nodes_in(first));
    Ok(())
}

#[test]
fn a_single_node_duplication_cannot_give_a_collapsed_graph_a_second_node() -> Outcome {
    let mut fixture = Fixture::new()?;
    let print = fixture.place(Kind::Print)?;
    fixture.plan_commit(&Refactor::Extract {
        graph: fixture.main,
        nodes: Vec::from([print]),
        into: Extraction::Collapse,
    })?;
    let session = fixture.authoring.session(fixture.main).ok_or("no graph")?;
    let found = session
        .graph()
        .nodes()
        .find(|node| matches!(node.kind(), Kind::Expand(_)));
    let (id, revision) = (found.map(|node| node.id()), session.revision());
    let id = id.ok_or("nothing was collapsed")?;
    let editing = fixture.authoring.edit(fixture.main);
    let refused = editing.apply(revision, Edit::Duplicate(id));
    assert_eq!(refused, Err(GraphError::OutOfScope));
    assert_eq!(fixture.nodes(), 1);
    Ok(())
}
