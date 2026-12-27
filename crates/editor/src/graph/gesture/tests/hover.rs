//! What the pointer is over while no gesture is running.

use super::*;
use crate::graph::Flag;
use crate::graph::geometry::flag_band;
use builder::Level;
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

#[test]
fn the_band_under_a_node_tells_what_the_output_says_of_it() -> Result<(), GraphError> {
    let (session, id) = linked()?;
    let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
    let under = at(flag_band(node).center());
    let mut state = interaction();
    let marked = vec![Flag {
        node: id,
        level: Level::Error,
        said: vec!["first thing", "second thing"],
    }];
    let event = mouse::Event::CursorMoved { position: under };
    let messages = send_flagged(&mut state, &session, event, under, marked);
    assert_eq!(label(&state), Some("first thing\nsecond thing"));
    assert!(messages.is_empty());
    // Where nothing is marked there is no band, and nothing to tell.
    drop(moved(&mut state, &session, under));
    assert_eq!(label(&state), None);
    Ok(())
}

#[test]
fn the_node_under_the_pointer_is_marked_until_it_leaves() -> Result<(), GraphError> {
    let (session, id) = linked()?;
    let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
    let mut state = interaction();
    drop(moved(&mut state, &session, at(bounds(node).center())));
    assert_eq!(state.over, Some(id));
    let pin = at(anchor(node, origin(node), true, 0));
    drop(moved(&mut state, &session, pin));
    assert_eq!(state.over, Some(id));
    drop(moved(&mut state, &session, at(Point::new(400.0, 450.0))));
    assert_eq!(state.over, None);
    Ok(())
}

#[test]
fn a_node_under_the_minimap_is_not_marked() -> Result<(), GraphError> {
    let (held, _) = session(Kind::Constant, Position::new(620, 390))?;
    let mut state = interaction();
    drop(moved(&mut state, &held, at(Point::new(660.0, 420.0))));
    assert_eq!(state.over, None);
    Ok(())
}
