//! The wire Insert Reroute splits is the one the canvas last saw the pointer on.

use super::{interaction, send_pointed, session};
use crate::graph::geometry::{anchor, origin};
use iced::{Point, mouse};
use std::cell::Cell;
use visual::graph::{Edit, Endpoint, GraphError, Kind, Position};

#[test]
fn the_wire_under_the_pointer_is_kept_and_remembered_when_left() -> Result<(), GraphError> {
    let (mut session, first) = session(Kind::Print, Position::new(0, 0))?;
    let second = session
        .apply(
            session.revision(),
            Edit::Add(Kind::Print, Position::new(400, 0)),
        )?
        .ok_or(GraphError::MissingNode)?;
    let graph = session.graph();
    let one = graph.node(first).ok_or(GraphError::MissingNode)?;
    let two = graph.node(second).ok_or(GraphError::MissingNode)?;
    let out = one.outputs().first().ok_or(GraphError::InvalidPin)?;
    let input = two.inputs().first().ok_or(GraphError::InvalidPin)?;
    let from = Endpoint {
        node: first,
        pin: out.pin,
    };
    let to = Endpoint {
        node: second,
        pin: input.pin,
    };
    session.apply(session.revision(), Edit::Connect(from, to))?;
    let graph = session.graph();
    let one = graph.node(first).ok_or(GraphError::MissingNode)?;
    let two = graph.node(second).ok_or(GraphError::MissingNode)?;
    let start = anchor(one, origin(one), true, 0);
    let end = anchor(two, origin(two), false, 0);
    // A wire between two pins at one height is straight.
    let middle = Point::new((start.x + end.x) / 2.0, (start.y + end.y) / 2.0);

    let pointed = Cell::new(None);
    let mut state = interaction();
    let moved = |to: Point| mouse::Event::CursorMoved { position: to };
    let over = Point::new(middle.x + 100.0, middle.y + 100.0);
    send_pointed(&mut state, &session, moved(over), over, &pointed);
    let held = pointed.get().ok_or(GraphError::MissingNode)?;
    assert!(held.under);
    assert_eq!(held.link.from, from);
    assert_eq!(held.revision, session.revision());

    let away = Point::new(over.x, over.y + 200.0);
    send_pointed(&mut state, &session, moved(away), away, &pointed);
    let held = pointed.get().ok_or(GraphError::MissingNode)?;
    assert!(!held.under, "left, and still remembered for the menu");
    Ok(())
}
