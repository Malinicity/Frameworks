use visual::graph::{Edit, Endpoint, GraphError, Kind, NodeId, Pin, Position, Session};

fn add(session: &mut Session, kind: Kind) -> Result<NodeId, GraphError> {
    session
        .apply(session.revision(), Edit::Add(kind, Position::new(0, 0)))?
        .ok_or(GraphError::MissingNode)
}

fn endpoint(node: NodeId, pin: Pin) -> Endpoint {
    Endpoint { node, pin }
}

#[test]
fn replacement_and_undo() -> Result<(), GraphError> {
    let mut session = Session::new(32, 32)?;
    let a = add(&mut session, Kind::Health)?;
    let b = add(&mut session, Kind::Damage)?;
    let target = add(&mut session, Kind::SetHealth)?;
    let input = endpoint(target, Pin::Value);
    session.apply(
        session.revision(),
        Edit::Connect(endpoint(a, Pin::Value), input),
    )?;
    let old = session.graph().edges().collect::<Vec<_>>();
    session.apply(
        session.revision(),
        Edit::Connect(endpoint(b, Pin::Amount), input),
    )?;
    let new = session.graph().edges().collect::<Vec<_>>();
    assert_ne!(new, old);
    assert_eq!(new.len(), 1);
    session.undo(session.revision())?;
    assert_eq!(session.graph().edges().collect::<Vec<_>>(), old);
    session.redo(session.revision())?;
    assert_eq!(session.graph().edges().collect::<Vec<_>>(), new);
    Ok(())
}

#[test]
fn refusal_is_atomic() -> Result<(), GraphError> {
    let mut session = Session::new(32, 32)?;
    let a = add(&mut session, Kind::Subtract)?;
    let b = add(&mut session, Kind::Subtract)?;
    let c = add(&mut session, Kind::Branch)?;
    session.apply(
        session.revision(),
        Edit::Connect(endpoint(a, Pin::Result), endpoint(b, Pin::Left)),
    )?;
    let before = session.graph().edges().collect::<Vec<_>>();
    let revision = session.revision();
    assert_eq!(
        session.apply(
            revision,
            Edit::Connect(endpoint(b, Pin::Result), endpoint(a, Pin::Left)),
        ),
        Err(GraphError::DataCycle)
    );
    assert_eq!(
        session.apply(
            revision,
            Edit::Connect(endpoint(a, Pin::Result), endpoint(c, Pin::Condition)),
        ),
        Err(GraphError::IncompatibleType)
    );
    assert_eq!(session.graph().edges().collect::<Vec<_>>(), before);
    assert_eq!(session.revision(), revision);
    Ok(())
}

#[test]
fn revisions_and_identity_survive_history() -> Result<(), GraphError> {
    let mut session = Session::new(32, 32)?;
    let stale = session.revision();
    let first = add(&mut session, Kind::Health)?;
    assert_eq!(
        session.apply(stale, Edit::Delete(first)),
        Err(GraphError::StaleRevision)
    );
    session.undo(session.revision())?;
    let second = add(&mut session, Kind::Health)?;
    assert_ne!(first, second);
    assert!(!session.can_redo());
    assert!(session.revision().number() > stale.number());
    Ok(())
}

#[test]
fn delete_restores_incident_edges() -> Result<(), GraphError> {
    let mut session = Session::new(32, 32)?;
    let a = add(&mut session, Kind::Health)?;
    let b = add(&mut session, Kind::Subtract)?;
    let c = add(&mut session, Kind::SetHealth)?;
    session.apply(
        session.revision(),
        Edit::Connect(endpoint(a, Pin::Value), endpoint(b, Pin::Left)),
    )?;
    session.apply(
        session.revision(),
        Edit::Connect(endpoint(b, Pin::Result), endpoint(c, Pin::Value)),
    )?;
    let before = session.graph().edges().collect::<Vec<_>>();
    session.apply(session.revision(), Edit::Delete(b))?;
    assert_eq!(session.graph().edges().count(), 0);
    session.undo(session.revision())?;
    assert_eq!(session.graph().edges().collect::<Vec<_>>(), before);
    session.redo(session.revision())?;
    assert_eq!(session.graph().edges().count(), 0);
    Ok(())
}

#[test]
fn execution_replacement_and_capacity() -> Result<(), GraphError> {
    let mut session = Session::new(4, 6)?;
    let a = add(&mut session, Kind::Damage)?;
    let b = add(&mut session, Kind::SetHealth)?;
    let c = add(&mut session, Kind::Branch)?;
    let d = add(&mut session, Kind::Damage)?;
    session.apply(
        session.revision(),
        Edit::Connect(endpoint(d, Pin::Next), endpoint(c, Pin::Enter)),
    )?;
    session.apply(
        session.revision(),
        Edit::Connect(endpoint(a, Pin::Next), endpoint(b, Pin::Enter)),
    )?;
    let revision = session.revision();
    assert_eq!(
        session.apply(
            revision,
            Edit::Connect(endpoint(a, Pin::Next), endpoint(c, Pin::Enter))
        ),
        Err(GraphError::Capacity)
    );
    session.clear_history();
    let previous = session.graph().edges().collect::<Vec<_>>();
    session.apply(
        revision,
        Edit::Connect(endpoint(a, Pin::Next), endpoint(c, Pin::Enter)),
    )?;
    // The output gives up its one destination; the input keeps the
    // predecessor it already had and gains another.
    let mut reached: Vec<_> = session.graph().sources(endpoint(c, Pin::Enter)).collect();
    reached.sort_by_key(|from| from.node);
    assert_eq!(reached, [endpoint(a, Pin::Next), endpoint(d, Pin::Next)]);
    assert_eq!(session.graph().sources(endpoint(b, Pin::Enter)).count(), 0);
    assert_eq!(session.graph().edges().count(), 2);
    session.undo(session.revision())?;
    assert_eq!(session.graph().edges().collect::<Vec<_>>(), previous);
    Ok(())
}
