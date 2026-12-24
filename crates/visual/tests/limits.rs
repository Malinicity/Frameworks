use visual::graph::{
    Counters, EdgeRecord, Edit, Endpoint, FrameRect, GraphData, GraphError, ImportError, Kind,
    MAX_EDGES, NodeRecord, Pin, Position, Properties, Session, Target,
};

#[test]
fn every_kind_admits_every_node_edit_and_replays_history() -> Result<(), GraphError> {
    for kind in Kind::ALL {
        let mut session = Session::new(4, 16)?;
        let id = session
            .apply(session.revision(), Edit::Add(kind, Position::new(3, 4)))?
            .ok_or(GraphError::MissingNode)?;
        let changed = Properties {
            target: Target::Global,
            enabled: false,
            breakpoint: true,
            development: false,
        };
        session.apply(session.revision(), Edit::Move(id, Position::new(30, 40)))?;
        session.apply(session.revision(), Edit::Rename(id, String::from("Edited")))?;
        session.apply(session.revision(), Edit::Properties(id, changed))?;
        session.apply(session.revision(), Edit::Delete(id))?;
        for _ in 0..4 {
            session.undo(session.revision())?;
        }
        let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
        assert_eq!(node.kind(), kind);
        assert_eq!(node.position(), Position::new(3, 4));
        assert_eq!(node.title(), kind.title());
        assert_eq!(node.properties(), Properties::default());
        for _ in 0..3 {
            session.redo(session.revision())?;
        }
        let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
        assert_eq!(node.position(), Position::new(30, 40));
        assert_eq!(node.title(), "Edited");
        assert_eq!(node.properties(), changed);
        session.redo(session.revision())?;
        assert!(session.graph().node(id).is_none());
    }
    Ok(())
}

#[test]
fn signed_coordinate_extremes_round_trip() -> Result<(), GraphError> {
    let low = Position::new(i32::MIN, i32::MIN);
    let high = Position::new(i32::MAX, i32::MAX);
    let mut session = Session::new(4, 8)?;
    let id = session
        .apply(session.revision(), Edit::Add(Kind::Branch, low))?
        .ok_or(GraphError::MissingNode)?;
    session.apply(session.revision(), Edit::Move(id, high))?;
    session.undo(session.revision())?;
    let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
    assert_eq!(node.position(), low);
    session.redo(session.revision())?;
    let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
    assert_eq!(node.position(), high);
    Ok(())
}

#[test]
fn frame_extents_are_bounded_by_size_and_coordinate_range() {
    let origin = Position::new(0, 0);
    let (w, h, max) = (
        FrameRect::MIN_WIDTH,
        FrameRect::MIN_HEIGHT,
        FrameRect::MAX_SIZE,
    );
    assert!(FrameRect::new(origin, w, h).is_ok());
    assert!(FrameRect::new(origin, max, max).is_ok());
    for (position, width, height) in [
        (origin, w - 1, h),
        (origin, w, h - 1),
        (origin, max + 1, h),
        (origin, w, max + 1),
        (origin, u32::MAX, u32::MAX),
        (Position::new(i32::MAX, 0), w, h),
        (Position::new(0, i32::MAX), w, h),
    ] {
        assert_eq!(
            FrameRect::new(position, width, height),
            Err(GraphError::InvalidFrameSize)
        );
    }
}

#[test]
fn every_reserved_identity_is_usable_and_the_next_one_is_refused() -> Result<(), GraphError> {
    const IDENTITIES: usize = 16_384;
    let mut session = Session::new(IDENTITIES, IDENTITIES + 1)?;
    for expected in 0..IDENTITIES {
        let id = session
            .apply(
                session.revision(),
                Edit::Add(Kind::Reroute, Position::new(0, 0)),
            )?
            .ok_or(GraphError::MissingNode)?;
        assert_eq!(id.number(), expected);
    }
    let revision = session.revision();
    let refused = session.apply(revision, Edit::Add(Kind::Reroute, Position::new(0, 0)));
    assert!(matches!(
        refused,
        Err(GraphError::Capacity | GraphError::Exhausted)
    ));
    assert_eq!(session.revision(), revision);
    assert_eq!(session.graph().nodes().count(), IDENTITIES);
    Ok(())
}

#[test]
fn stale_identities_and_rejections_consume_nothing() -> Result<(), GraphError> {
    let mut session = Session::new(8, 16)?;
    let first = session
        .apply(
            session.revision(),
            Edit::Add(Kind::Health, Position::new(0, 0)),
        )?
        .ok_or(GraphError::MissingNode)?;
    let gone = session
        .apply(
            session.revision(),
            Edit::Add(Kind::Health, Position::new(9, 9)),
        )?
        .ok_or(GraphError::MissingNode)?;
    let stale_revision = session.revision();
    session.apply(session.revision(), Edit::Delete(gone))?;
    let revision = session.revision();
    for edit in [
        Edit::Move(gone, Position::new(1, 1)),
        Edit::Rename(gone, String::from("Ghost")),
        Edit::Properties(gone, Properties::default()),
        Edit::Delete(gone),
        Edit::Duplicate(gone),
    ] {
        assert_eq!(session.apply(revision, edit), Err(GraphError::MissingNode));
    }
    assert_eq!(
        session.apply(revision, Edit::Rename(first, String::new())),
        Err(GraphError::InvalidTitle)
    );
    assert_eq!(
        session.apply(stale_revision, Edit::Add(Kind::Health, Position::new(0, 0))),
        Err(GraphError::StaleRevision)
    );
    assert_eq!(session.revision(), revision);
    assert_eq!(session.graph().nodes().count(), 1);
    let next = session
        .apply(revision, Edit::Add(Kind::Health, Position::new(0, 0)))?
        .ok_or(GraphError::MissingNode)?;
    assert_eq!(next.number(), gone.number() + 1);
    Ok(())
}

#[test]
fn predecessors_of_one_input_share_the_connection_budget() -> Result<(), ImportError> {
    let sources = MAX_EDGES + 1;
    let join = sources;
    let spare = join + 1;
    let record = |id| NodeRecord {
        id,
        kind: Kind::Death,
        title: None,
        position: Position::new(0, 0),
        properties: Properties::default(),
        trigger: None,
        literal: None,
        given: visual::graph::Given::default(),
    };
    let edge = |(from, id): (usize, u64)| EdgeRecord {
        id,
        from: (from, Pin::Next),
        to: (join, Pin::Enter),
    };
    let data = GraphData {
        counters: Counters {
            nodes: spare + 1,
            edges: u64::try_from(MAX_EDGES).map_err(|_| GraphError::Exhausted)?,
            frames: 0,
        },
        nodes: (0..=spare).map(record).collect(),
        edges: (0..MAX_EDGES).zip(1..).map(edge).collect(),
        frames: Vec::new(),
    };
    let mut session = Session::restore(&data, spare + 1, 8)?;
    let before = session.snapshot()?;
    let find = |session: &Session, number: usize| {
        let mut nodes = session.graph().nodes();
        let found = nodes.find(|node| node.id().number() == number);
        found.map(|node| node.id()).ok_or(GraphError::MissingNode)
    };
    let at = |node, pin| Endpoint { node, pin };
    let input = at(find(&session, join)?, Pin::Enter);
    let one_more = at(find(&session, MAX_EDGES)?, Pin::Next);
    let refused = session.apply(session.revision(), Edit::Connect(one_more, input));
    assert_eq!(refused, Err(GraphError::TooManyConnections));
    assert!(session.snapshot()? == before);
    assert!(!session.can_undo());
    // Sending a connected output elsewhere adds nothing to the count.
    let held = at(find(&session, 0)?, Pin::Next);
    let elsewhere = at(find(&session, spare)?, Pin::Enter);
    session.apply(session.revision(), Edit::Connect(held, elsewhere))?;
    assert_eq!(session.graph().link_count(), MAX_EDGES);
    assert_eq!(session.graph().sources(input).count(), MAX_EDGES - 1);
    session.undo(session.revision())?;
    // The identity the retarget spent stays spent; the connections are back.
    assert!(session.snapshot()?.edges == before.edges);
    Ok(())
}
