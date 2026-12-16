use visual::graph::{Edit, FrameRect, GraphError, Kind, MembershipEdit, Position, Session};

#[test]
fn frame_layout_and_members_share_one_history_entry() -> Result<(), GraphError> {
    let mut session = Session::new(8, 32)?;
    let a = session
        .apply(
            session.revision(),
            Edit::Add(Kind::Health, Position::new(40, 50)),
        )?
        .ok_or(GraphError::MissingNode)?;
    let b = session
        .apply(
            session.revision(),
            Edit::Add(Kind::SetHealth, Position::new(260, 80)),
        )?
        .ok_or(GraphError::MissingNode)?;
    let initial = FrameRect::new(Position::new(10, 10), 500, 240)?;
    let id = session.add_frame(session.revision(), "Health", initial, &[a, b])?;
    let moved = initial.at(Position::new(30, 40))?;
    session.layout_frame(session.revision(), id, moved)?;
    assert_eq!(
        session
            .graph()
            .node(a)
            .ok_or(GraphError::MissingNode)?
            .position(),
        Position::new(60, 80)
    );
    assert_eq!(
        session
            .graph()
            .node(b)
            .ok_or(GraphError::MissingNode)?
            .position(),
        Position::new(280, 110)
    );
    session.undo(session.revision())?;
    assert_eq!(
        session
            .graph()
            .frame(id)
            .ok_or(GraphError::MissingFrame)?
            .rect(),
        initial
    );
    assert_eq!(
        session
            .graph()
            .node(a)
            .ok_or(GraphError::MissingNode)?
            .position(),
        Position::new(40, 50)
    );
    session.redo(session.revision())?;
    let larger = FrameRect::new(moved.position(), 600, 300)?;
    session.layout_frame(session.revision(), id, larger)?;
    assert_eq!(
        session
            .graph()
            .node(a)
            .ok_or(GraphError::MissingNode)?
            .position(),
        Position::new(60, 80)
    );
    session.rename_frame(session.revision(), id, "Damage")?;
    session.delete_frame(session.revision(), id)?;
    assert!(session.graph().frame(id).is_none());
    assert_eq!(session.graph().nodes().count(), 2);
    session.undo(session.revision())?;
    assert_eq!(
        session
            .graph()
            .frame(id)
            .ok_or(GraphError::MissingFrame)?
            .title(),
        "Damage"
    );
    Ok(())
}

#[test]
fn frame_refusals_are_atomic_and_member_identity_survives_undo() -> Result<(), GraphError> {
    let mut session = Session::new(8, 32)?;
    let id = session
        .apply(
            session.revision(),
            Edit::Add(Kind::Health, Position::new(i32::MAX, 50)),
        )?
        .ok_or(GraphError::MissingNode)?;
    let original = FrameRect::new(Position::new(0, 0), 300, 200)?;
    let frame = session.add_frame(session.revision(), "Frame", original, &[id])?;
    let revision = session.revision();
    assert_eq!(
        session.layout_frame(revision, frame, original.at(Position::new(1, 0))?),
        Err(GraphError::Exhausted)
    );
    assert_eq!(session.revision(), revision);
    assert_eq!(
        session
            .graph()
            .frame(frame)
            .ok_or(GraphError::MissingFrame)?
            .rect(),
        original
    );
    assert_eq!(
        session
            .graph()
            .node(id)
            .ok_or(GraphError::MissingNode)?
            .position(),
        Position::new(i32::MAX, 50)
    );
    assert_eq!(
        FrameRect::new(Position::new(0, 0), 0, 100),
        Err(GraphError::InvalidFrameSize)
    );
    session.apply(session.revision(), Edit::Delete(id))?;
    assert_eq!(session.graph().frame_members(frame).count(), 0);
    session.undo(session.revision())?;
    assert_eq!(session.graph().frame_members(frame).count(), 1);
    Ok(())
}

#[test]
fn frame_history_replays_without_allocations() -> Result<(), GraphError> {
    let mut session = Session::new(8, 32)?;
    let node = session
        .apply(
            session.revision(),
            Edit::Add(Kind::Health, Position::new(30, 40)),
        )?
        .ok_or(GraphError::MissingNode)?;
    let initial = FrameRect::new(Position::new(0, 0), 300, 200)?;
    let frame = session.add_frame(session.revision(), "Frame", initial, &[node])?;
    let moved = initial.at(Position::new(40, 20))?;
    session.layout_frame(session.revision(), frame, moved)?;
    let mut result = Ok(());
    let measured = allocation_counter::measure(|| {
        result = (|| -> Result<(), GraphError> {
            for _ in 0..64 {
                session.undo(session.revision())?;
                assert_eq!(
                    session
                        .graph()
                        .frame(frame)
                        .ok_or(GraphError::MissingFrame)?
                        .rect(),
                    initial
                );
                session.redo(session.revision())?;
                assert_eq!(
                    session
                        .graph()
                        .frame(frame)
                        .ok_or(GraphError::MissingFrame)?
                        .rect(),
                    moved
                );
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
fn membership_edits_are_atomic_and_reversible() -> Result<(), GraphError> {
    let mut session = Session::new(8, 32)?;
    let a = session
        .apply(
            session.revision(),
            Edit::Add(Kind::Health, Position::new(40, 50)),
        )?
        .ok_or(GraphError::MissingNode)?;
    let b = session
        .apply(
            session.revision(),
            Edit::Add(Kind::Health, Position::new(80, 90)),
        )?
        .ok_or(GraphError::MissingNode)?;
    let rect = FrameRect::new(Position::new(0, 0), 300, 200)?;
    let frame = session.add_frame(session.revision(), "Frame", rect, &[a])?;
    let before = session.revision();
    assert_eq!(
        session.edit_frame_members(before, frame, MembershipEdit::Attach, &[b, b]),
        Err(GraphError::InvalidSelection)
    );
    assert_eq!(session.revision(), before);
    session.edit_frame_members(before, frame, MembershipEdit::Attach, &[a, b])?;
    assert_eq!(session.graph().frame_members(frame).count(), 2);
    let revision = session.revision();
    assert_eq!(
        session.edit_frame_members(before, frame, MembershipEdit::Detach, &[a]),
        Err(GraphError::StaleRevision)
    );
    assert_eq!(
        session.edit_frame_members(revision, frame, MembershipEdit::Attach, &[a, b]),
        Err(GraphError::NoChange)
    );
    assert_eq!(session.revision(), revision);
    session.edit_frame_members(revision, frame, MembershipEdit::Detach, &[a])?;
    assert_eq!(
        session
            .graph()
            .frame_members(frame)
            .map(|node| node.id())
            .collect::<Vec<_>>(),
        vec![b]
    );
    let mut result = Ok(());
    let measured = allocation_counter::measure(|| {
        result = (|| -> Result<(), GraphError> {
            for _ in 0..64 {
                session.undo(session.revision())?;
                assert_eq!(session.graph().frame_members(frame).count(), 2);
                session.redo(session.revision())?;
                assert_eq!(session.graph().frame_members(frame).count(), 1);
            }
            Ok(())
        })();
    });
    result?;
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.bytes_total, 0);
    session.layout_frame(session.revision(), frame, rect.at(Position::new(10, 20))?)?;
    assert_eq!(
        session
            .graph()
            .node(a)
            .ok_or(GraphError::MissingNode)?
            .position(),
        Position::new(40, 50)
    );
    assert_eq!(
        session
            .graph()
            .node(b)
            .ok_or(GraphError::MissingNode)?
            .position(),
        Position::new(90, 110)
    );
    Ok(())
}
