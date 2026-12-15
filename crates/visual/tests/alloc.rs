use visual::graph::{Edit, Endpoint, GraphError, Kind, Pin, Position, Session};

#[test]
fn warmed_edits_do_not_allocate() -> Result<(), GraphError> {
    let mut session = Session::new(64, 512)?;
    let from = session
        .apply(
            session.revision(),
            Edit::Add(Kind::Health, Position::new(0, 0)),
        )?
        .ok_or(GraphError::MissingNode)?;
    let to = session
        .apply(
            session.revision(),
            Edit::Add(Kind::SetHealth, Position::new(100, 0)),
        )?
        .ok_or(GraphError::MissingNode)?;
    let source = Endpoint {
        node: from,
        pin: Pin::Value,
    };
    let target = Endpoint {
        node: to,
        pin: Pin::Value,
    };
    let mut result = Ok(());
    let measured = allocation_counter::measure(|| {
        result = (|| -> Result<(), GraphError> {
            for x in 1..=64 {
                session.apply(session.revision(), Edit::Move(from, Position::new(x, 0)))?;
                session.apply(session.revision(), Edit::Connect(source, target))?;
                session.undo(session.revision())?;
                session.redo(session.revision())?;
                session.apply(session.revision(), Edit::Disconnect(target))?;
                // Exercise the actual public projection without materializing a list.
                std::hint::black_box(session.graph().edges().count());
                std::hint::black_box(session.graph().node(from));
            }
            Ok(())
        })();
    });
    result?;
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.bytes_total, 0);
    Ok(())
}
