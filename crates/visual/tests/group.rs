use visual::graph::{Edit, Endpoint, Fragment, GraphError, Kind, NodeId, Pin, Position, Session};

fn add(session: &mut Session, kind: Kind, position: Position) -> Result<NodeId, GraphError> {
    session
        .apply(session.revision(), Edit::Add(kind, position))?
        .ok_or(GraphError::MissingNode)
}

fn pin(node: NodeId, pin: Pin) -> Endpoint {
    Endpoint { node, pin }
}

#[test]
fn group_clipboard_preserves_internal_edges_and_relative_positions() -> Result<(), GraphError> {
    let mut source = Session::new(12, 32)?;
    let a = add(&mut source, Kind::Health, Position::new(20, 40))?;
    let b = add(&mut source, Kind::Subtract, Position::new(120, 90))?;
    let c = add(&mut source, Kind::SetHealth, Position::new(220, 90))?;
    source.apply(
        source.revision(),
        Edit::Connect(pin(a, Pin::Value), pin(b, Pin::Left)),
    )?;
    source.apply(
        source.revision(),
        Edit::Connect(pin(b, Pin::Result), pin(c, Pin::Value)),
    )?;
    let fragment = Fragment::capture(source.graph(), &[a, b])?;
    let mut destination = Session::new(12, 32)?;
    add(&mut destination, Kind::Damage, Position::new(0, 0))?;
    let ids =
        destination.paste_fragment(destination.revision(), &fragment, Position::new(400, 500))?;
    let [x, y] = ids.as_slice() else {
        return Err(GraphError::InvalidSelection);
    };
    assert_ne!(*x, a);
    assert_eq!(
        destination
            .graph()
            .node(*x)
            .ok_or(GraphError::MissingNode)?
            .position(),
        Position::new(400, 500)
    );
    assert_eq!(
        destination
            .graph()
            .node(*y)
            .ok_or(GraphError::MissingNode)?
            .position(),
        Position::new(500, 550)
    );
    let link = destination
        .graph()
        .edges()
        .next()
        .ok_or(GraphError::InvalidPin)?;
    assert_eq!(link.from, pin(*x, Pin::Value));
    assert_eq!(link.to, pin(*y, Pin::Left));
    assert_eq!(destination.graph().edges().count(), 1);
    destination.undo(destination.revision())?;
    assert_eq!(destination.graph().nodes().count(), 1);
    destination.redo(destination.revision())?;
    assert_eq!(destination.graph().edges().next(), Some(link));
    Ok(())
}

#[test]
fn group_delete_and_disconnect_restore_all_incident_edges() -> Result<(), GraphError> {
    let mut session = Session::new(8, 32)?;
    let a = add(&mut session, Kind::Health, Position::new(0, 0))?;
    let b = add(&mut session, Kind::Subtract, Position::new(100, 0))?;
    let c = add(&mut session, Kind::SetHealth, Position::new(200, 0))?;
    let d = add(&mut session, Kind::Damage, Position::new(0, 100))?;
    for (from, to) in [
        (pin(a, Pin::Value), pin(b, Pin::Left)),
        (pin(d, Pin::Amount), pin(b, Pin::Right)),
        (pin(b, Pin::Result), pin(c, Pin::Value)),
    ] {
        session.apply(session.revision(), Edit::Connect(from, to))?;
    }
    let before = session.graph().edges().collect::<Vec<_>>();
    session.delete_nodes(session.revision(), &[a, b])?;
    assert_eq!(session.graph().nodes().count(), 2);
    assert_eq!(session.graph().edges().count(), 0);
    session.undo(session.revision())?;
    assert_eq!(session.graph().edges().collect::<Vec<_>>(), before);
    session.redo(session.revision())?;
    session.undo(session.revision())?;
    session.disconnect_nodes(session.revision(), &[a, b])?;
    assert_eq!(session.graph().nodes().count(), 4);
    assert_eq!(session.graph().edges().count(), 0);
    session.undo(session.revision())?;
    assert_eq!(session.graph().edges().collect::<Vec<_>>(), before);
    Ok(())
}

#[test]
fn rejected_group_changes_preserve_revision_history_and_ids() -> Result<(), GraphError> {
    let mut session = Session::new(3, 16)?;
    let a = add(&mut session, Kind::Health, Position::new(0, 0))?;
    let b = add(&mut session, Kind::SetHealth, Position::new(100, 0))?;
    let fragment = Fragment::capture(session.graph(), &[a, b])?;
    let revision = session.revision();
    assert_eq!(
        session.paste_fragment(revision, &fragment, Position::new(0, 0)),
        Err(GraphError::Capacity)
    );
    assert_eq!(
        session.delete_nodes(revision, &[b, a]),
        Err(GraphError::InvalidSelection)
    );
    assert_eq!(
        session.move_nodes(
            revision,
            vec![(a, Position::new(20, 0)), (a, Position::new(30, 0))]
        ),
        Err(GraphError::InvalidSelection)
    );
    assert_eq!(session.revision(), revision);
    assert_eq!(session.graph().nodes().count(), 2);
    assert_eq!(
        session
            .graph()
            .node(a)
            .ok_or(GraphError::MissingNode)?
            .position(),
        Position::new(0, 0)
    );
    let c = add(&mut session, Kind::Damage, Position::new(0, 0))?;
    assert_eq!(c.number(), 2);
    Ok(())
}

#[test]
fn group_history_does_not_allocate() -> Result<(), GraphError> {
    let mut session = Session::new(12, 32)?;
    let a = add(&mut session, Kind::Health, Position::new(0, 0))?;
    let b = add(&mut session, Kind::SetHealth, Position::new(100, 0))?;
    session.apply(
        session.revision(),
        Edit::Connect(pin(a, Pin::Value), pin(b, Pin::Value)),
    )?;
    session.move_nodes(
        session.revision(),
        vec![(a, Position::new(20, 40)), (b, Position::new(120, 40))],
    )?;
    let fragment = Fragment::capture(session.graph(), &[a, b])?;
    let ids = session.paste_fragment(session.revision(), &fragment, Position::new(300, 400))?;
    session.delete_nodes(session.revision(), &ids)?;
    let mut result = Ok(());
    let measured = allocation_counter::measure(|| {
        result = (|| -> Result<(), GraphError> {
            for _ in 0..64 {
                for _ in 0..3 {
                    session.undo(session.revision())?;
                }
                assert_eq!(session.graph().nodes().count(), 2);
                for _ in 0..3 {
                    session.redo(session.revision())?;
                }
                assert_eq!(session.graph().nodes().count(), 2);
            }
            Ok(())
        })();
    });
    result?;
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.bytes_total, 0);
    Ok(())
}
