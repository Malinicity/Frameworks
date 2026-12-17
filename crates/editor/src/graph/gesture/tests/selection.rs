//! What Shift, Ctrl and Alt make of a press on a node, the background or a pin.

use super::*;
use crate::studio::Combine;
use iced::keyboard::Modifiers;
use visual::graph::DisconnectScope;

const LEFT: mouse::Button = mouse::Button::Left;
const BODY: Point = Point::new(360.0, 215.0);

fn click(modifiers: Modifiers) -> Result<Option<Combine>, GraphError> {
    let (session, _) = session(Kind::Health, Position::new(300, 200))?;
    let mut state = interaction();
    state.modifiers = modifiers;
    let messages = send(&mut state, &session, press(LEFT), at(BODY));
    Ok(messages.iter().find_map(|message| match message {
        Message::SelectNode(_, _, _, combine) => Some(*combine),
        _ => None,
    }))
}

fn drag(modifiers: Modifiers) -> Result<Option<Combine>, GraphError> {
    let (session, _) = session(Kind::Health, Position::new(300, 200))?;
    let mut state = interaction();
    state.modifiers = modifiers;
    let start = at(Point::new(20.0, 20.0));
    drop(send(&mut state, &session, press(LEFT), start));
    let end = at(Point::new(700.0, 450.0));
    let messages = send(&mut state, &session, release(LEFT), end);
    Ok(messages.iter().find_map(|message| match message {
        Message::SelectArea(_, _, _, combine) => Some(*combine),
        _ => None,
    }))
}

#[test]
fn shift_click_adds_the_node() -> Result<(), GraphError> {
    assert_eq!(click(Modifiers::SHIFT)?, Some(Combine::Add));
    Ok(())
}

#[test]
fn control_click_toggles_the_node() -> Result<(), GraphError> {
    assert_eq!(click(Modifiers::CTRL)?, Some(Combine::Toggle));
    Ok(())
}

#[test]
fn a_plain_marquee_replaces() -> Result<(), GraphError> {
    assert_eq!(drag(Modifiers::empty())?, Some(Combine::Replace));
    Ok(())
}

#[test]
fn a_shift_marquee_adds() -> Result<(), GraphError> {
    assert_eq!(drag(Modifiers::SHIFT)?, Some(Combine::Add));
    Ok(())
}

#[test]
fn a_control_marquee_removes() -> Result<(), GraphError> {
    assert_eq!(drag(Modifiers::CTRL)?, Some(Combine::Remove));
    Ok(())
}

#[test]
fn a_control_shift_marquee_toggles() -> Result<(), GraphError> {
    let both = Modifiers::CTRL | Modifiers::SHIFT;
    assert_eq!(drag(both)?, Some(Combine::Toggle));
    Ok(())
}

#[test]
fn an_empty_click_with_a_modifier_keeps_the_selection() -> Result<(), GraphError> {
    let (session, _) = session(Kind::Health, Position::new(300, 200))?;
    let mut state = interaction();
    state.modifiers = Modifiers::SHIFT;
    let empty = at(Point::new(20.0, 20.0));
    drop(send(&mut state, &session, press(LEFT), empty));
    assert!(send(&mut state, &session, release(LEFT), empty).is_empty());
    Ok(())
}

#[test]
fn alt_click_on_a_pin_breaks_its_connections_and_starts_no_wire() -> Result<(), GraphError> {
    let (session, id) = session(Kind::Health, Position::new(300, 200))?;
    let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
    let pin = at(anchor(node, origin(node), true, 0));
    let mut state = interaction();
    state.modifiers = Modifiers::ALT;
    let messages = send(&mut state, &session, press(LEFT), pin);
    let broken = messages.iter().any(|message| {
        matches!(
            message,
            Message::Commit(_, _, Edit::DisconnectAll(DisconnectScope::Output(pin)))
                if pin.node == id
        )
    });
    assert!(broken);
    assert!(state.active.is_none());
    Ok(())
}
