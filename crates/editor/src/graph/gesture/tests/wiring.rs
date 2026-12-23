//! What a pointer drag from a pin, or a double click, asks the studio for.

use super::*;
use crate::studio::{Command, WireAct};
use iced::keyboard::Modifiers;
use visual::graph::{DataType, Endpoint, Pin};

const LEFT: mouse::Button = mouse::Button::Left;

fn node(session: &mut Session, kind: Kind, x: i32) -> Result<NodeId, GraphError> {
    let edit = Edit::Add(kind, Position::new(x, 100));
    let id = session.apply(session.revision(), edit)?;
    id.ok_or(GraphError::MissingNode)
}

fn pin(session: &Session, id: NodeId, output: bool, index: usize) -> Result<Point, GraphError> {
    let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
    Ok(at(anchor(node, origin(node), output, index)))
}

fn drag(state: &mut Interaction, session: &Session, from: Point, to: Point) -> Vec<Message> {
    drop(send(state, session, press(LEFT), from));
    send(state, session, release(LEFT), to)
}

#[test]
fn a_wire_released_on_empty_canvas_asks_for_a_node() -> Result<(), GraphError> {
    let mut session = Session::new(8, 16)?;
    let id = node(&mut session, Kind::Health, 100)?;
    let from = pin(&session, id, true, 0)?;
    let empty = at(Point::new(600.0, 400.0));
    let messages = drag(&mut interaction(), &session, from, empty);
    let asked = messages.iter().any(|message| {
        matches!(
            message,
            Message::Wire(WireAct::Released { endpoint, output: true, place, .. })
                if endpoint.node == id && place.position == Position::new(600, 400)
        )
    });
    assert!(asked);
    Ok(())
}

#[test]
fn a_wire_released_low_on_the_canvas_keeps_the_choices_in_view() -> Result<(), GraphError> {
    let mut session = Session::new(8, 16)?;
    let id = node(&mut session, Kind::Health, 100)?;
    let from = pin(&session, id, true, 0)?;
    let low = at(Point::new(300.0, BOUNDS.height - 10.0));
    let messages = drag(&mut interaction(), &session, from, low);
    let room = at(Point::new(300.0, BOUNDS.height - 362.0));
    let asked = messages.iter().any(|message| {
        matches!(
            message,
            Message::Wire(WireAct::Released { place, .. }) if place.screen == room
        )
    });
    assert!(asked, "{messages:?}");
    Ok(())
}

#[test]
fn the_conversions_of_a_low_pin_open_near_it() -> Result<(), GraphError> {
    let mut session = Session::new(8, 16)?;
    let whole = node(&mut session, Kind::Literal(DataType::Integer), 40)?;
    let edit = Edit::Add(Kind::Add, Position::new(460, 440));
    let sum = session.apply(session.revision(), edit)?;
    let sum = sum.ok_or(GraphError::MissingNode)?;
    let from = pin(&session, whole, true, 0)?;
    let to = pin(&session, sum, false, 0)?;
    let messages = drag(&mut interaction(), &session, from, to);
    let room = Point::new(to.x, at(Point::new(0.0, BOUNDS.height - 200.0)).y);
    let asked = messages.iter().any(|message| {
        matches!(
            message,
            Message::Wire(WireAct::Refused { place, .. }) if place.screen == room
        )
    });
    assert!(asked, "{messages:?}");
    Ok(())
}

#[test]
fn a_wire_released_outside_the_canvas_asks_for_nothing() -> Result<(), GraphError> {
    let mut session = Session::new(8, 16)?;
    let id = node(&mut session, Kind::Health, 100)?;
    let from = pin(&session, id, true, 0)?;
    let outside = Point::new(2000.0, 2000.0);
    assert!(drag(&mut interaction(), &session, from, outside).is_empty());
    Ok(())
}

#[test]
fn a_wire_released_on_a_pin_of_another_type_reports_both_ends() -> Result<(), GraphError> {
    let mut session = Session::new(8, 16)?;
    let whole = node(&mut session, Kind::Literal(DataType::Integer), 40)?;
    let sum = node(&mut session, Kind::Add, 460)?;
    let from = pin(&session, whole, true, 0)?;
    let to = pin(&session, sum, false, 0)?;
    let messages = drag(&mut interaction(), &session, from, to);
    let expected = Endpoint {
        node: sum,
        pin: Pin::Left,
    };
    let asked = messages.iter().any(|message| {
        matches!(
            message,
            Message::Wire(WireAct::Refused { to, .. }) if *to == expected
        )
    });
    assert!(asked);
    Ok(())
}

#[test]
fn a_control_drag_between_two_outputs_asks_to_move_the_connections() -> Result<(), GraphError> {
    let mut session = Session::new(8, 16)?;
    let old = node(&mut session, Kind::Health, 40)?;
    let new = node(&mut session, Kind::Health, 460)?;
    let from = pin(&session, old, true, 0)?;
    let to = pin(&session, new, true, 0)?;
    let mut state = interaction();
    state.modifiers = Modifiers::CTRL;
    let messages = drag(&mut state, &session, from, to);
    let asked = messages.iter().any(|message| {
        matches!(
            message,
            Message::Wire(WireAct::Transfer { from, to, output: true, .. })
                if from.node == old && to.node == new
        )
    });
    assert!(asked);
    Ok(())
}

#[test]
fn a_control_drag_to_the_other_side_is_refused() -> Result<(), GraphError> {
    let mut session = Session::new(8, 16)?;
    let old = node(&mut session, Kind::Health, 40)?;
    let sum = node(&mut session, Kind::Add, 460)?;
    let from = pin(&session, old, true, 0)?;
    let to = pin(&session, sum, false, 0)?;
    let mut state = interaction();
    state.modifiers = Modifiers::CTRL;
    let messages = drag(&mut state, &session, from, to);
    assert!(
        messages
            .iter()
            .any(|message| matches!(message, Message::Reject(GraphError::InvalidPin)))
    );
    Ok(())
}

#[test]
fn a_double_click_on_a_node_asks_for_its_definition() -> Result<(), GraphError> {
    let (session, _) = session(Kind::Health, Position::new(300, 200))?;
    let body = at(Point::new(360.0, 215.0));
    let mut state = interaction();
    let first = drag(&mut state, &session, body, body);
    let asks = |messages: &[Message]| {
        let mut messages = messages.iter();
        messages.any(|message| matches!(message, Message::Shortcut(Command::Definition)))
    };
    assert!(!asks(&first));
    let second = send(&mut state, &session, press(LEFT), body);
    assert!(asks(&second));
    Ok(())
}

#[test]
fn a_double_click_on_a_wire_asks_for_a_reroute() -> Result<(), GraphError> {
    let mut session = Session::new(8, 16)?;
    let value = node(&mut session, Kind::Constant, 40)?;
    let sum = node(&mut session, Kind::Add, 560)?;
    let from = Endpoint {
        node: value,
        pin: Pin::Value,
    };
    let to = Endpoint {
        node: sum,
        pin: Pin::Left,
    };
    session.apply(session.revision(), Edit::Connect(from, to))?;
    let link = session.graph().edges().next();
    let link = link.ok_or(GraphError::MissingNode)?;
    let (shape, _, _) = crate::graph::shapes::WireShape::resolve(session.graph(), link)?;
    let middle = at(Point::new(
        (shape.from.x + shape.to.x) * 0.5,
        (shape.from.y + shape.to.y) * 0.5,
    ));
    let mut state = interaction();
    drop(drag(&mut state, &session, middle, middle));
    let second = send(&mut state, &session, press(LEFT), middle);
    let asked = second.iter().any(|message| {
        matches!(
            message,
            Message::Wire(WireAct::Reroute { link: asked, .. }) if asked.id == link.id
        )
    });
    assert!(asked);
    Ok(())
}
