use visual::graph::{Edit, Endpoint, GraphError, Kind, Pin, Position, Session};

/// A document may hold thousands of graphs, so one takes room for the nodes it
/// has, not for the most it may hold.
#[test]
fn an_empty_graph_takes_little_room() -> Result<(), GraphError> {
    let mut made = Ok(());
    let measured = allocation_counter::measure(|| {
        made = Session::new(16_384, 4_096).map(drop);
    });
    made?;
    let bytes = measured.bytes_total;
    assert!(bytes < 1 << 20, "{bytes} bytes for a graph with no node");
    Ok(())
}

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

#[test]
fn warmed_joins_and_retargets_do_not_allocate() -> Result<(), GraphError> {
    let mut session = Session::new(16, 1024)?;
    let mut place = |kind| -> Result<_, GraphError> {
        let edit = Edit::Add(kind, Position::new(0, 0));
        let placed = session.apply(session.revision(), edit)?;
        placed.ok_or(GraphError::MissingNode)
    };
    let sources = [
        place(Kind::Death)?,
        place(Kind::Death)?,
        place(Kind::Death)?,
        place(Kind::Death)?,
    ];
    let join = place(Kind::Death)?;
    let other = place(Kind::Death)?;
    let at = |node, pin| Endpoint { node, pin };
    let mut result = Ok(());
    let measured = allocation_counter::measure(|| {
        result = (|| -> Result<(), GraphError> {
            for _ in 0..32 {
                for node in sources {
                    let link = Edit::Connect(at(node, Pin::Next), at(join, Pin::Enter));
                    session.apply(session.revision(), link)?;
                }
                for node in sources {
                    let link = Edit::Connect(at(node, Pin::Next), at(other, Pin::Enter));
                    session.apply(session.revision(), link)?;
                    session.undo(session.revision())?;
                    let link = Edit::Unlink(at(node, Pin::Next), at(join, Pin::Enter));
                    session.apply(session.revision(), link)?;
                }
            }
            Ok(())
        })();
    });
    result?;
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.bytes_total, 0);
    Ok(())
}
