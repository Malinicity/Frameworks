//! Arranging the nodes of a graph.

use super::{Arrangement, WireShape, arrange};
use crate::graph::geometry::bounds;
use visual::graph::{Edit, Endpoint, GraphError, Kind, NodeId, Position, Session};

type Outcome = Result<(), GraphError>;

struct Built {
    session: Session,
    nodes: [NodeId; 4],
}

/// A branch with one print on each side and a third after the first, placed
/// with no order at all.
fn tangle() -> Result<Built, GraphError> {
    let mut session = Session::new(8, 16)?;
    let mut add = |kind, x, y| {
        session
            .apply(session.revision(), Edit::Add(kind, Position::new(x, y)))?
            .ok_or(GraphError::MissingNode)
    };
    let nodes = [
        add(Kind::Branch, 500, 300)?,
        add(Kind::Print, 0, 0)?,
        add(Kind::Print, 40, 20)?,
        add(Kind::Print, 100, 900)?,
    ];
    let [branch, taken, other, last] = nodes;
    for (from, output, to) in [(branch, 0, taken), (branch, 1, other), (taken, 0, last)] {
        let graph = session.graph();
        let source = graph.node(from).ok_or(GraphError::MissingNode)?;
        let target = graph.node(to).ok_or(GraphError::MissingNode)?;
        let from = Endpoint {
            node: from,
            pin: source
                .outputs()
                .get(output)
                .ok_or(GraphError::InvalidPin)?
                .pin,
        };
        let to = Endpoint {
            node: to,
            pin: target.inputs().first().ok_or(GraphError::InvalidPin)?.pin,
        };
        session.apply(session.revision(), Edit::Connect(from, to))?;
    }
    Ok(Built { session, nodes })
}

#[test]
fn arranging_lays_the_flow_from_left_to_right_without_overlaps() -> Outcome {
    let Built { mut session, nodes } = tangle()?;
    let moves = arrange(session.graph(), &nodes, Arrangement::Auto)?;
    session.move_nodes(session.revision(), moves)?;
    let graph = session.graph();
    let area = |id| graph.node(id).map(bounds).ok_or(GraphError::MissingNode);
    for link in graph.edges() {
        let (from, to) = (area(link.from.node)?, area(link.to.node)?);
        assert!(from.x + from.width < to.x, "{link:?}");
    }
    for (at, first) in nodes.iter().enumerate() {
        for second in nodes.iter().skip(at + 1) {
            assert!(
                !area(*first)?.intersects(&area(*second)?),
                "{first:?} {second:?}"
            );
        }
    }
    let [_, taken, other, _] = nodes;
    assert!(
        area(taken)?.y < area(other)?.y,
        "the branch keeps its order"
    );
    Ok(())
}

#[test]
fn arranging_what_is_arranged_moves_nothing() -> Outcome {
    let Built { mut session, nodes } = tangle()?;
    let moves = arrange(session.graph(), &nodes, Arrangement::Auto)?;
    session.move_nodes(session.revision(), moves)?;
    for (id, position) in arrange(session.graph(), &nodes, Arrangement::Auto)? {
        let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
        assert_eq!(node.position(), position);
    }
    Ok(())
}
#[test]
fn align_and_distribute_share_rendered_bounds() -> Result<(), GraphError> {
    let mut session = Session::new(8, 16)?;
    let mut ids = Vec::new();
    for (x, y) in [(0, 20), (250, 80), (700, 150)] {
        ids.push(
            session
                .apply(
                    session.revision(),
                    Edit::Add(Kind::Health, Position::new(x, y)),
                )?
                .ok_or(GraphError::MissingNode)?,
        );
    }
    let moves = arrange(session.graph(), &ids, Arrangement::Top)?;
    session.move_nodes(session.revision(), moves)?;
    assert!(
        session
            .graph()
            .nodes()
            .all(|node| node.position().y() == 20)
    );
    let moves = arrange(session.graph(), &ids, Arrangement::Horizontal)?;
    session.move_nodes(session.revision(), moves)?;
    let mut nodes = session.graph().nodes();
    let first = nodes.next().ok_or(GraphError::MissingNode)?;
    let middle = nodes.next().ok_or(GraphError::MissingNode)?;
    let last = nodes.next().ok_or(GraphError::MissingNode)?;
    assert_eq!(first.position().x(), 0);
    assert_eq!(middle.position().x(), 350);
    assert_eq!(last.position().x(), 700);
    Ok(())
}

#[test]
fn straightening_levels_the_wire_into_each_node() -> Result<(), GraphError> {
    let mut session = Session::new(8, 16)?;
    let mut add = |kind, x, y| {
        session
            .apply(session.revision(), Edit::Add(kind, Position::new(x, y)))?
            .ok_or(GraphError::MissingNode)
    };
    let branch = add(Kind::Branch, 0, 40)?;
    let first = add(Kind::Print, 400, 200)?;
    let second = add(Kind::Print, 800, 0)?;
    let end = |node: NodeId, output: bool, at: usize| {
        let node = session.graph().node(node)?;
        let pins = if output {
            node.outputs()
        } else {
            node.inputs()
        };
        Some(Endpoint {
            node: node.id(),
            pin: pins.get(at)?.pin,
        })
    };
    let wires = [
        (end(branch, true, 1), end(first, false, 0)),
        (end(first, true, 0), end(second, false, 0)),
    ];
    for (from, to) in wires {
        let (from, to) = (
            from.ok_or(GraphError::InvalidPin)?,
            to.ok_or(GraphError::InvalidPin)?,
        );
        session.apply(session.revision(), Edit::Connect(from, to))?;
    }
    let moves = arrange(
        session.graph(),
        &[second, first, branch],
        Arrangement::Straighten,
    )?;
    session.move_nodes(session.revision(), moves)?;
    for link in session.graph().edges() {
        let (shape, ..) = WireShape::resolve(session.graph(), link)?;
        assert_eq!(shape.from.y, shape.to.y, "{link:?}");
    }
    let held = session
        .graph()
        .node(branch)
        .ok_or(GraphError::MissingNode)?;
    assert_eq!(held.position().y(), 40);
    Ok(())
}

fn join(
    session: &mut Session,
    (from, output): (NodeId, usize),
    (to, input): (NodeId, usize),
) -> Outcome {
    let graph = session.graph();
    let source = graph.node(from).ok_or(GraphError::MissingNode)?;
    let target = graph.node(to).ok_or(GraphError::MissingNode)?;
    let from = Endpoint {
        node: from,
        pin: source
            .outputs()
            .get(output)
            .ok_or(GraphError::InvalidPin)?
            .pin,
    };
    let to = Endpoint {
        node: to,
        pin: target
            .inputs()
            .get(input)
            .ok_or(GraphError::InvalidPin)?
            .pin,
    };
    session.apply(session.revision(), Edit::Connect(from, to))?;
    Ok(())
}

#[test]
fn the_execution_chain_stays_in_one_row_with_the_node_that_starts_it() -> Outcome {
    let mut session = Session::new(8, 16)?;
    let mut add = |kind, x, y| {
        session
            .apply(session.revision(), Edit::Add(kind, Position::new(x, y)))?
            .ok_or(GraphError::MissingNode)
    };
    let damage = add(Kind::Damage, 300, 400)?;
    let health = add(Kind::Health, 10, 700)?;
    let subtract = add(Kind::Subtract, 20, 10)?;
    let set = add(Kind::SetHealth, 0, 600)?;
    let branch = add(Kind::Branch, 700, 20)?;
    // Execution leaves Damage as its first output, the amount as its second.
    join(&mut session, (damage, 0), (set, 0))?;
    join(&mut session, (health, 0), (subtract, 0))?;
    join(&mut session, (damage, 1), (subtract, 1))?;
    join(&mut session, (subtract, 0), (set, 1))?;
    join(&mut session, (set, 0), (branch, 0))?;
    let nodes = [damage, health, subtract, set, branch];
    let moves = arrange(session.graph(), &nodes, Arrangement::Auto)?;
    session.move_nodes(session.revision(), moves)?;
    let level = |from, to| -> Result<f32, GraphError> {
        let link = session
            .graph()
            .edges()
            .find(|link| link.from.node == from && link.to.node == to)
            .ok_or(GraphError::MissingNode)?;
        let (shape, _, _) = WireShape::resolve(session.graph(), link)?;
        Ok(shape.to.y - shape.from.y)
    };
    assert_eq!(level(damage, set)?, 0.0, "execution runs straight on");
    assert_eq!(level(set, branch)?, 0.0, "and keeps running straight");
    Ok(())
}
