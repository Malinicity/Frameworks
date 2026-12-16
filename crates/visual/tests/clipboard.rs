use visual::graph::{
    DisconnectScope, Edit, Endpoint, GraphError, Kind, NodeId, Pin, Position, Session, Target,
};

fn add(session: &mut Session, kind: Kind) -> Result<NodeId, GraphError> {
    session
        .apply(session.revision(), Edit::Add(kind, Position::new(0, 0)))?
        .ok_or(GraphError::MissingNode)
}

fn endpoint(node: NodeId, pin: Pin) -> Endpoint {
    Endpoint { node, pin }
}

#[test]
fn clipboard_survives_source_deletion_and_cross_document_paste() -> Result<(), GraphError> {
    let mut source = Session::new(8, 16)?;
    let id = add(&mut source, Kind::SetHealth)?;
    source.apply(source.revision(), Edit::Rename(id, String::from("Restore")))?;
    let mut properties = source
        .graph()
        .node(id)
        .ok_or(GraphError::MissingNode)?
        .properties();
    properties.target = Target::Entity;
    properties.enabled = false;
    properties.breakpoint = true;
    source.apply(source.revision(), Edit::Properties(id, properties))?;
    let template = source
        .graph()
        .node(id)
        .ok_or(GraphError::MissingNode)?
        .template();
    source.apply(source.revision(), Edit::Delete(id))?;
    let mut destination = Session::new(8, 16)?;
    add(&mut destination, Kind::Damage)?;
    let position = Position::new(30, 40);
    let pasted = destination
        .apply(destination.revision(), Edit::Paste(template, position))?
        .ok_or(GraphError::MissingNode)?;
    let node = destination
        .graph()
        .node(pasted)
        .ok_or(GraphError::MissingNode)?;
    assert_eq!(node.title(), "Restore");
    assert_eq!(node.kind(), Kind::SetHealth);
    assert_eq!(node.position(), position);
    assert_eq!(node.properties(), properties);
    assert_eq!(destination.graph().edges().count(), 0);
    destination.undo(destination.revision())?;
    assert!(destination.graph().node(pasted).is_none());
    destination.redo(destination.revision())?;
    assert_eq!(
        destination
            .graph()
            .node(pasted)
            .ok_or(GraphError::MissingNode)?
            .properties(),
        properties
    );
    Ok(())
}

#[test]
fn disconnect_fanout_and_incident_links_are_one_history_entry() -> Result<(), GraphError> {
    let mut session = Session::new(8, 32)?;
    let source = add(&mut session, Kind::Health)?;
    let a = add(&mut session, Kind::Subtract)?;
    let b = add(&mut session, Kind::SetHealth)?;
    let c = add(&mut session, Kind::Compare)?;
    let output = endpoint(source, Pin::Value);
    for (from, to) in [
        (output, endpoint(a, Pin::Left)),
        (output, endpoint(b, Pin::Value)),
        (endpoint(a, Pin::Result), endpoint(c, Pin::Left)),
    ] {
        session.apply(session.revision(), Edit::Connect(from, to))?;
    }
    let before = session.graph().edges().collect::<Vec<_>>();
    session.apply(
        session.revision(),
        Edit::DisconnectAll(DisconnectScope::Output(output)),
    )?;
    assert_eq!(session.graph().edges().count(), 1);
    session.undo(session.revision())?;
    assert_eq!(session.graph().edges().collect::<Vec<_>>(), before);
    session.apply(
        session.revision(),
        Edit::DisconnectAll(DisconnectScope::Node(a)),
    )?;
    assert_eq!(session.graph().edges().count(), 1);
    session.undo(session.revision())?;
    assert_eq!(session.graph().edges().collect::<Vec<_>>(), before);
    Ok(())
}

#[test]
fn self_link_and_invalid_disconnect_do_not_mutate() -> Result<(), GraphError> {
    let mut session = Session::new(4, 8)?;
    let id = add(&mut session, Kind::SetHealth)?;
    let revision = session.revision();
    assert_eq!(
        session.apply(
            revision,
            Edit::Connect(endpoint(id, Pin::Next), endpoint(id, Pin::Enter))
        ),
        Err(GraphError::SelfConnection)
    );
    assert_eq!(
        session.apply(
            revision,
            Edit::DisconnectAll(DisconnectScope::Output(endpoint(id, Pin::Enter)))
        ),
        Err(GraphError::InvalidPin)
    );
    assert_eq!(
        session.apply(revision, Edit::DisconnectAll(DisconnectScope::Node(id))),
        Err(GraphError::NoChange)
    );
    assert_eq!(session.revision(), revision);
    assert_eq!(session.graph().edges().count(), 0);
    Ok(())
}

#[test]
fn disconnect_history_reuses_owned_delta() -> Result<(), GraphError> {
    let mut session = Session::new(8, 16)?;
    let a = add(&mut session, Kind::Health)?;
    let b = add(&mut session, Kind::Subtract)?;
    let c = add(&mut session, Kind::SetHealth)?;
    let output = endpoint(a, Pin::Value);
    session.apply(
        session.revision(),
        Edit::Connect(output, endpoint(b, Pin::Left)),
    )?;
    session.apply(
        session.revision(),
        Edit::Connect(output, endpoint(c, Pin::Value)),
    )?;
    session.apply(
        session.revision(),
        Edit::DisconnectAll(DisconnectScope::Output(output)),
    )?;
    let mut result = Ok(());
    let measured = allocation_counter::measure(|| {
        result = (|| -> Result<(), GraphError> {
            for _ in 0..64 {
                session.undo(session.revision())?;
                assert_eq!(session.graph().edges().count(), 2);
                session.redo(session.revision())?;
                assert_eq!(session.graph().edges().count(), 0);
            }
            Ok(())
        })();
    });
    result?;
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.bytes_total, 0);
    Ok(())
}
