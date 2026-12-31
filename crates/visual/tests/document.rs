use std::error::Error;
use visual::document::{
    DocumentData, DocumentId, FormatError, GraphId, NamedGraph, Problem, SCHEMA_VERSION, decode,
    encode,
};
use visual::graph::{
    Edit, Endpoint, FrameRect, GraphError, ImportError, Kind, Node, NodeId, Pin, Position,
    Properties, Session, Target,
};

type Outcome = Result<(), Box<dyn Error>>;

#[derive(Debug)]
struct Failure(&'static str);

impl std::fmt::Display for Failure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0)
    }
}

impl Error for Failure {}

fn graph(error: GraphError) -> Failure {
    Failure(error.message())
}

fn format(error: FormatError) -> Failure {
    Failure(error.problem.message())
}

fn import(error: ImportError) -> Failure {
    Failure(error.message())
}

fn add(session: &mut Session, kind: Kind, x: i32, y: i32) -> Result<NodeId, Failure> {
    session
        .apply(session.revision(), Edit::Add(kind, Position::new(x, y)))
        .map_err(graph)?
        .ok_or(Failure("node was not created"))
}

fn link(session: &mut Session, from: (NodeId, Pin), to: (NodeId, Pin)) -> Result<(), Failure> {
    let endpoint = |(node, pin)| Endpoint { node, pin };
    session
        .apply(
            session.revision(),
            Edit::Connect(endpoint(from), endpoint(to)),
        )
        .map_err(graph)?;
    Ok(())
}

/// Every catalog kind, links of each value type, identity holes, non-default
/// properties, Unicode titles, extreme coordinates and a frame with members.
fn authored() -> Result<Session, Failure> {
    let mut session = Session::new(128, 512).map_err(graph)?;
    let mut ids = Vec::new();
    for (index, kind) in Kind::ALL.into_iter().enumerate() {
        ids.push(add(&mut session, kind, index as i32 * 300 - 2000, -40)?);
    }
    let of = |kind: Kind| -> Result<NodeId, Failure> {
        Kind::ALL
            .iter()
            .position(|candidate| *candidate == kind)
            .and_then(|index| ids.get(index).copied())
            .ok_or(Failure("kind was not created"))
    };
    link(
        &mut session,
        (of(Kind::Damage)?, Pin::Next),
        (of(Kind::SetHealth)?, Pin::Enter),
    )?;
    link(
        &mut session,
        (of(Kind::Health)?, Pin::Value),
        (of(Kind::Subtract)?, Pin::Left),
    )?;
    link(
        &mut session,
        (of(Kind::Subtract)?, Pin::Result),
        (of(Kind::SetHealth)?, Pin::Value),
    )?;
    link(
        &mut session,
        (of(Kind::Compare)?, Pin::Result),
        (of(Kind::Branch)?, Pin::Condition),
    )?;
    link(
        &mut session,
        (of(Kind::Branch)?, Pin::False),
        (of(Kind::Death)?, Pin::Enter),
    )?;
    let gone = add(&mut session, Kind::Health, 1, 1)?;
    let last = add(&mut session, Kind::Constant, i32::MIN, i32::MAX)?;
    link(
        &mut session,
        (gone, Pin::Value),
        (of(Kind::Add)?, Pin::Left),
    )?;
    link(
        &mut session,
        (last, Pin::Value),
        (of(Kind::Add)?, Pin::Right),
    )?;
    session
        .apply(session.revision(), Edit::Delete(gone))
        .map_err(graph)?;
    session
        .apply(
            session.revision(),
            Edit::Rename(
                of(Kind::Print)?,
                String::from("Daño \"crítico\" \\ 漢字 👩‍💻\ttab"),
            ),
        )
        .map_err(graph)?;
    session
        .apply(
            session.revision(),
            Edit::Properties(
                of(Kind::Delay)?,
                Properties {
                    target: Target::Global,
                    enabled: false,
                    breakpoint: true,
                    development: false,
                },
            ),
        )
        .map_err(graph)?;
    let dropped = session
        .add_frame(
            session.revision(),
            "Temporary",
            FrameRect::new(Position::new(0, 0), 400, 300).map_err(graph)?,
            &[],
        )
        .map_err(graph)?;
    session
        .add_frame(
            session.revision(),
            "Comentario · vida",
            FrameRect::new(Position::new(-500, -200), 1200, 640).map_err(graph)?,
            ids.get(..4).ok_or(Failure("members"))?,
        )
        .map_err(graph)?;
    session
        .delete_frame(session.revision(), dropped)
        .map_err(graph)?;
    Ok(session)
}

fn document(session: &Session) -> Result<DocumentData, Failure> {
    let graphs = Vec::from([
        NamedGraph {
            id: GraphId::new(0),
            name: "Event Graph".into(),
            data: session.snapshot().map_err(graph)?,
        },
        NamedGraph {
            id: GraphId::new(7),
            name: "Inicialización".into(),
            data: Session::new(8, 8)
                .map_err(graph)?
                .snapshot()
                .map_err(graph)?,
        },
    ]);
    Ok(DocumentData::new(
        DocumentId::new(0x5e0c_2a9b_7d1f_43e8_a6b4_c3d2_e1f0_0917),
        graphs,
    ))
}

#[test]
fn roundtrip_preserves_content_identities_and_bytes() -> Outcome {
    let session = authored()?;
    let original = document(&session)?;
    let text = encode(&original).map_err(format)?;
    assert_eq!(text, encode(&original).map_err(format)?);
    let parsed = decode(&text).map_err(format)?;
    assert_eq!(parsed, original);
    assert_eq!(encode(&parsed).map_err(format)?, text);
    assert_eq!(
        decode(&text.replace('\n', "\r\n")).map_err(format)?,
        original
    );

    let first = parsed.graphs.first().ok_or(Failure("graph"))?;
    let restored = Session::restore(&first.data, 128, 512).map_err(import)?;
    assert!(
        restored
            .graph()
            .edges()
            .all(|edge| session.graph().edges().any(|other| other == edge))
    );
    assert_eq!(
        restored.graph().edges().count(),
        session.graph().edges().count()
    );
    assert!(
        restored
            .graph()
            .nodes()
            .map(|node| (
                node.id(),
                node.kind(),
                node.title(),
                node.position(),
                node.properties()
            ))
            .eq(session.graph().nodes().map(|node| (
                node.id(),
                node.kind(),
                node.title(),
                node.position(),
                node.properties()
            )))
    );
    assert_eq!(restored.snapshot().map_err(graph)?, first.data);
    assert!(!restored.can_undo() && !restored.can_redo());
    Ok(())
}

#[test]
fn editing_after_restore_never_reuses_stored_identities() -> Outcome {
    let session = authored()?;
    let data = session.snapshot().map_err(graph)?;
    let mut restored = Session::restore(&data, 128, 512).map_err(import)?;
    let fresh = add(&mut restored, Kind::Health, 0, 0)?;
    assert_eq!(fresh.number(), data.counters.nodes);
    let sink = add(&mut restored, Kind::Multiply, 0, 0)?;
    link(&mut restored, (fresh, Pin::Value), (sink, Pin::Left))?;
    let edge = restored
        .graph()
        .edges()
        .find(|edge| edge.to.node == sink)
        .ok_or(Failure("edge"))?;
    assert_eq!(edge.id.number(), data.counters.edges + 1);
    let frame = restored
        .add_frame(
            restored.revision(),
            "Next",
            FrameRect::new(Position::new(0, 0), 400, 300).map_err(graph)?,
            &[],
        )
        .map_err(graph)?;
    assert_eq!(frame.number(), data.counters.frames);
    Ok(())
}

#[test]
fn members_recoverable_only_from_history_are_not_stored() -> Outcome {
    let mut session = Session::new(8, 32).map_err(graph)?;
    let kept = add(&mut session, Kind::Health, 0, 0)?;
    let removed = add(&mut session, Kind::Health, 300, 0)?;
    let frame = session
        .add_frame(
            session.revision(),
            "Pair",
            FrameRect::new(Position::new(0, 0), 700, 300).map_err(graph)?,
            &[kept, removed],
        )
        .map_err(graph)?;
    session
        .apply(session.revision(), Edit::Delete(removed))
        .map_err(graph)?;
    let data = session.snapshot().map_err(graph)?;
    assert_eq!(
        data.frames.first().map(|frame| frame.members.as_slice()),
        Some([0].as_slice())
    );
    session.undo(session.revision()).map_err(graph)?;
    assert_eq!(
        session.graph().frame_members(frame).map(Node::id).count(),
        2
    );
    Ok(())
}

#[test]
fn content_tokens_track_undo_back_to_saved_content() -> Outcome {
    let mut session = authored()?;
    let saved = session.content();
    let node = add(&mut session, Kind::Health, 0, 0)?;
    let edited = session.content();
    assert_ne!(edited, saved);
    session.undo(session.revision()).map_err(graph)?;
    assert_eq!(session.content(), saved);
    session.redo(session.revision()).map_err(graph)?;
    assert_eq!(session.content(), edited);
    session.undo(session.revision()).map_err(graph)?;
    // A different edit at the same history depth is different content.
    add(&mut session, Kind::Constant, 0, 0)?;
    assert_ne!(session.content(), edited);
    assert_ne!(session.content(), saved);
    let refused = session.apply(session.revision(), Edit::Delete(node));
    assert_eq!(refused, Err(GraphError::MissingNode));
    let before = session.content();
    session.clear_history();
    assert_eq!(session.content(), before);
    Ok(())
}

#[test]
fn large_graph_roundtrips() -> Outcome {
    let count = 10_000;
    let mut session = Session::new(count, count).map_err(graph)?;
    for index in 0..count {
        add(&mut session, Kind::Health, index as i32, -(index as i32))?;
        if index % 2048 == 2047 {
            session.clear_history();
        }
    }
    let original = document(&session)?;
    let text = encode(&original).map_err(format)?;
    assert_eq!(decode(&text).map_err(format)?, original);
    Ok(())
}

const VALID: &str = "frameworks-document 1
catalog core 1
document 000000000000000000000000000000aa
graph 0 \"Event Graph\"
counters nodes=4 edges=2 frames=1
node 0 damage character
node 1 health character
node 3 set-health character disabled breakpoint \"Apply damage\"
edge 1 0.next -> 3.enter
edge 2 1.value -> 3.value
layout
place 0 34 115
place 1 62 265
place 3 493 112
frame 0 15 62 1135 365 \"Damage handling\" 0 1 3
end graph
end document
";

fn rejected(text: &str) -> Result<Problem, Failure> {
    match decode(text) {
        // Which connection is at fault is told apart; see `broken.rs`.
        Err(error) => Ok(match error.problem {
            Problem::Broken(_, held) => Problem::Import(held.reason()),
            other => other,
        }),
        Ok(document) => match document.graphs.first() {
            Some(graph) => match Session::restore(&graph.data, 64, 64) {
                Err(error) => Ok(Problem::Import(error.reason())),
                Ok(_) => Err(Failure("an invalid document was admitted")),
            },
            None => Err(Failure("an empty document was admitted")),
        },
    }
}

fn altered(from: &str, to: &str) -> String {
    VALID.replacen(from, to, 1)
}

#[test]
fn the_reference_document_is_valid() -> Outcome {
    let document = decode(VALID).map_err(format)?;
    let data = &document.graphs.first().ok_or(Failure("graph"))?.data;
    Session::restore(data, 64, 64).map_err(import)?;
    assert_eq!(encode(&document).map_err(format)?, VALID);
    Ok(())
}

#[test]
fn every_truncation_is_rejected() -> Outcome {
    let closing = VALID.len() - 1;
    for end in (0..closing).filter(|end| VALID.is_char_boundary(*end)) {
        let prefix = VALID.get(..end).ok_or(Failure("prefix"))?;
        assert!(
            decode(prefix).is_err(),
            "prefix of {end} bytes was admitted"
        );
    }
    Ok(())
}

#[test]
fn incompatible_and_unknown_content_is_rejected() -> Outcome {
    let newer = ["frameworks-document ", &(SCHEMA_VERSION + 1).to_string()].concat();
    let cases = [
        (
            altered("frameworks-document 1", &newer),
            Problem::NewerSchema,
        ),
        (
            altered("catalog core 1", "catalog core 9"),
            Problem::NewerCatalog,
        ),
        (
            altered("frameworks-document 1", "{\"nodes\": []}"),
            Problem::NotADocument,
        ),
        (
            altered("health character", "teleport character"),
            Problem::UnknownName,
        ),
        (
            altered("health character", "health squad"),
            Problem::UnknownName,
        ),
        (altered("1.value ->", "1.aura ->"), Problem::UnknownName),
        (
            altered("layout\n", "script \"rm -rf\"\nlayout\n"),
            Problem::UnknownRecord,
        ),
        (
            altered("health character", "health character glowing"),
            Problem::Malformed,
        ),
        (
            altered("\"Apply damage\"", "\"Apply damage"),
            Problem::Malformed,
        ),
        (
            altered("\"Apply damage\"", "\"Apply \\q damage\""),
            Problem::Malformed,
        ),
        (
            altered("place 1 62 265", "place 1 62 99999999999"),
            Problem::Malformed,
        ),
        (altered("place 1 62 265\n", ""), Problem::MisplacedLayout),
        (altered("\"Event Graph\"", "\"\""), Problem::InvalidName),
        (
            altered("end document\n", "end document\nextra\n"),
            Problem::TrailingContent,
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(rejected(&text)?, expected, "{text}");
    }
    Ok(())
}

#[test]
fn structural_corruption_is_rejected() -> Outcome {
    let graph = |error| Problem::Import(ImportError::Graph(error));
    let import = Problem::Import;
    let cases = [
        (
            altered("node 1 health", "node 0 health").replace("place 1", "place 0"),
            import(ImportError::IdentityOrder),
        ),
        (
            altered("nodes=4", "nodes=3"),
            import(ImportError::CounterTooLow),
        ),
        (
            altered("edges=2", "edges=1"),
            import(ImportError::CounterTooLow),
        ),
        (
            altered("frames=1", "frames=0"),
            import(ImportError::CounterTooLow),
        ),
        (
            altered("nodes=4", "nodes=999999"),
            import(ImportError::Capacity),
        ),
        (
            altered("1.value -> 3.value", "2.value -> 3.value"),
            import(ImportError::MissingNode),
        ),
        (
            altered("1.value -> 3.value", "1.next -> 3.value"),
            graph(GraphError::InvalidPin),
        ),
        (
            altered("1.value -> 3.value", "1.value -> 3.enter"),
            graph(GraphError::IncompatibleType),
        ),
        (
            altered("edge 2 1.value -> 3.value", "edge 2 0.next -> 3.enter"),
            import(ImportError::ExecutionFanOut),
        ),
        (
            altered("\" 0 1 3", "\" 0 2 3"),
            import(ImportError::MissingMember),
        ),
        (
            altered("\" 0 1 3", "\" 3 1 0"),
            import(ImportError::IdentityOrder),
        ),
        (
            altered("1135 365", "1 365"),
            graph(GraphError::InvalidFrameSize),
        ),
        (
            altered("\"Apply damage\"", "\"   \""),
            graph(GraphError::InvalidTitle),
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(rejected(&text)?, expected, "{text}");
    }
    Ok(())
}

#[test]
fn data_cycles_and_occupied_inputs_are_rejected() -> Outcome {
    let body = "frameworks-document 1
catalog core 1
document 000000000000000000000000000000aa
graph 0 \"Loop\"
counters nodes=2 edges=2 frames=0
node 0 add character
node 1 multiply character
EDGES
layout
place 0 0 0
place 1 300 0
end graph
end document
";
    let cycle = body.replace(
        "EDGES",
        "edge 1 0.result -> 1.left\nedge 2 1.result -> 0.left",
    );
    assert_eq!(
        rejected(&cycle)?,
        Problem::Import(ImportError::Graph(GraphError::DataCycle))
    );
    let occupied = body.replace(
        "EDGES",
        "edge 1 0.result -> 1.left\nedge 2 0.result -> 1.left",
    );
    assert_eq!(
        rejected(&occupied)?,
        Problem::Import(ImportError::OccupiedInput)
    );
    Ok(())
}

#[test]
fn oversized_input_is_rejected_before_parsing() -> Outcome {
    let huge = "x".repeat(visual::document::MAX_BYTES + 1);
    assert_eq!(rejected(&huge)?, Problem::TooLarge);
    let long = altered("\"Apply damage\"", &"a".repeat(300 * 1024));
    assert_eq!(rejected(&long)?, Problem::LineTooLong);
    Ok(())
}

#[test]
fn every_catalog_kind_survives_a_round_trip_under_a_name_of_its_own() -> Outcome {
    let kinds: Vec<Kind> = Kind::ALL.into_iter().chain(Kind::GENERAL).collect();
    let mut session = Session::new(128, 512).map_err(graph)?;
    for (index, kind) in kinds.iter().enumerate() {
        add(&mut session, *kind, i32::try_from(index)? * 10, 0)?;
    }
    let original = document(&session)?;
    let text = encode(&original).map_err(format)?;
    let parsed = decode(&text).map_err(format)?;
    assert_eq!(parsed, original);
    let first = parsed.graphs.first().ok_or(Failure("graph"))?;
    let restored = Session::restore(&first.data, 128, 512).map_err(import)?;
    assert!(
        restored
            .graph()
            .nodes()
            .map(Node::kind)
            .eq(kinds.iter().copied())
    );
    // No two kinds share the word a document writes for them.
    let words: Vec<&str> = text
        .lines()
        .filter(|line| line.starts_with("node "))
        .filter_map(|line| line.split(' ').nth(2))
        .collect();
    let mut unique = words.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(words.len(), kinds.len());
    assert_eq!(unique.len(), kinds.len());
    Ok(())
}

/// Only a document that uses it asks for the schema that can say it.
#[test]
fn a_node_left_to_the_debug_build_is_saved_and_read_back() -> Outcome {
    let mut session = Session::new(8, 8).map_err(graph)?;
    let id = add(&mut session, Kind::Print, 0, 0)?;
    let plain = encode(&document(&session)?).map_err(format)?;
    assert!(!plain.contains("development"));
    assert!(!plain.starts_with("frameworks-document 9\n"), "{plain}");
    let properties = Properties {
        development: true,
        ..Properties::default()
    };
    session
        .apply(session.revision(), Edit::Properties(id, properties))
        .map_err(graph)?;
    let told = document(&session)?;
    let text = encode(&told).map_err(format)?;
    assert!(text.starts_with("frameworks-document 9\n"), "{text}");
    assert_eq!(decode(&text).map_err(format)?, told);
    // The schemas before it do not know the word.
    let older = text.replacen("frameworks-document 9", "frameworks-document 8", 1);
    assert!(decode(&older).is_err());
    Ok(())
}

/// A number of a condition or of an act stands for a row, and the panel says which.
#[test]
fn the_number_of_a_condition_is_said_by_the_name_of_its_row() -> Result<(), &'static str> {
    use visual::semantic::{Act, Check};
    let sample = include_str!("../../../examples/action_sample/smith.fwdoc");
    let held = visual::document::decode(sample).map_err(|_| "the sample does not decode")?;
    let symbols = &held.symbols;
    let asks = Check::Attribute {
        key: 1.into(),
        at_least: 1,
    };
    let reads = asks.reads().ok_or("an attribute stands for a row")?;
    assert_eq!(symbols.row_name(reads, 1), Some("Health"));
    assert_eq!(symbols.row_name(reads, 0), None);
    let item = Act::StartQuest(0.into())
        .reads()
        .ok_or("a quest stands for a row")?;
    assert_eq!(symbols.row_name(item, 0), Some("gather_herbs"));
    assert_eq!(symbols.row_name(item, 999), None);
    assert_eq!(Check::Always.reads(), None);
    Ok(())
}
