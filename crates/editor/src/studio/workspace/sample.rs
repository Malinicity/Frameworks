//! Demonstration content offered at startup and from the File menu.

use super::{Document, HISTORY_RESERVE, NODE_RESERVE};
use visual::graph::{Edit, Endpoint, FrameRect, GraphError, Kind, NodeId, Pin, Position, Session};

pub(super) fn document(key: u64) -> Result<Document, GraphError> {
    let mut event = Session::new(NODE_RESERVE, HISTORY_RESERVE)?;
    player_health(&mut event)?;
    event.clear_history();

    let mut initialization = Session::new(NODE_RESERVE, HISTORY_RESERVE)?;
    let ready = add(&mut initialization, Kind::Damage, 70, 100)?;
    initialization.apply(
        initialization.revision(),
        Edit::Rename(ready, String::from("On Ready")),
    )?;
    add(&mut initialization, Kind::SetHealth, 350, 100)?;
    initialization.clear_history();

    let mut death = Session::new(NODE_RESERVE, HISTORY_RESERVE)?;
    add(&mut death, Kind::Death, 100, 100)?;
    death.clear_history();

    Ok(Document::assemble(
        key,
        String::from("PlayerHealth"),
        [
            ("Event Graph".into(), event),
            ("Initialization".into(), initialization),
            ("Death Flow".into(), death),
        ],
        true,
    ))
}

fn add(session: &mut Session, kind: Kind, x: i32, y: i32) -> Result<NodeId, GraphError> {
    session
        .apply(session.revision(), Edit::Add(kind, Position::new(x, y)))?
        .ok_or(GraphError::MissingNode)
}

fn player_health(session: &mut Session) -> Result<(), GraphError> {
    let event = add(session, Kind::Damage, 34, 115)?;
    let health = add(session, Kind::Health, 62, 265)?;
    let subtract = add(session, Kind::Subtract, 268, 190)?;
    let setter = add(session, Kind::SetHealth, 493, 112)?;
    let compare = add(session, Kind::Compare, 493, 276)?;
    let branch = add(session, Kind::Branch, 719, 112)?;
    let death = add(session, Kind::Death, 934, 112)?;
    for (a, ap, b, bp) in [
        (event, Pin::Next, setter, Pin::Enter),
        (health, Pin::Value, subtract, Pin::Left),
        (event, Pin::Amount, subtract, Pin::Right),
        (subtract, Pin::Result, setter, Pin::Value),
        (subtract, Pin::Result, compare, Pin::Left),
        (setter, Pin::Next, branch, Pin::Enter),
        (compare, Pin::Result, branch, Pin::Condition),
        (branch, Pin::True, death, Pin::Enter),
    ] {
        session.apply(
            session.revision(),
            Edit::Connect(Endpoint { node: a, pin: ap }, Endpoint { node: b, pin: bp }),
        )?;
    }
    session.add_frame(
        session.revision(),
        "Update player health when damage is received",
        FrameRect::new(Position::new(15, 62), 1135, 365)?,
        &[event, health, subtract, setter, compare, branch, death],
    )?;
    Ok(())
}
