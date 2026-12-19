//! What the pointer is over while no gesture is running.

use super::*;
use visual::graph::{Endpoint, Pin};

fn linked() -> Result<(Session, NodeId), GraphError> {
    let (mut session, value) = session(Kind::Constant, Position::new(40, 100))?;
    let edit = Edit::Add(Kind::Add, Position::new(560, 100));
    let sum = session.apply(session.revision(), edit)?;
    let from = Endpoint {
        node: value,
        pin: Pin::Value,
    };
    let to = Endpoint {
        node: sum.ok_or(GraphError::MissingNode)?,
        pin: Pin::Left,
    };
    session.apply(session.revision(), Edit::Connect(from, to))?;
    Ok((session, value))
}

fn moved(state: &mut Interaction, session: &Session, to: Point) -> Vec<Message> {
    let event = mouse::Event::CursorMoved { position: to };
    send(state, session, event, to)
}

fn label(state: &Interaction) -> Option<&str> {
    state.hover.as_ref().map(|hover| hover.caption().label())
}

#[test]
fn a_pin_under_the_pointer_is_described() -> Result<(), GraphError> {
    let (session, id) = linked()?;
    let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
    let mut state = interaction();
    let pin = at(anchor(node, origin(node), true, 0));
    let messages = moved(&mut state, &session, pin);
    assert_eq!(label(&state), Some("Value · f64 · output"));
    assert!(messages.is_empty());
    Ok(())
}

#[test]
fn a_connection_under_the_pointer_names_its_ends() -> Result<(), GraphError> {
    let (session, _) = linked()?;
    let link = session.graph().edges().next();
    let link = link.ok_or(GraphError::MissingNode)?;
    let (shape, _, _) = crate::graph::shapes::WireShape::resolve(session.graph(), link)?;
    let middle = Point::new(
        (shape.from.x + shape.to.x) * 0.5,
        (shape.from.y + shape.to.y) * 0.5,
    );
    let mut state = interaction();
    drop(moved(&mut state, &session, at(middle)));
    assert_eq!(label(&state), Some("Float Constant → Add (Pure)"));
    Ok(())
}

#[test]
fn leaving_for_empty_canvas_clears_the_description() -> Result<(), GraphError> {
    let (session, id) = linked()?;
    let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
    let mut state = interaction();
    let pin = at(anchor(node, origin(node), true, 0));
    drop(moved(&mut state, &session, pin));
    drop(moved(&mut state, &session, at(Point::new(400.0, 450.0))));
    assert_eq!(label(&state), None);
    Ok(())
}
