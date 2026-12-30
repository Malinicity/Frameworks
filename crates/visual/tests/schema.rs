//! Graph identity counter and the symmetry between writing and reading.

use visual::document::{
    DocumentData, DocumentId, FormatError, GraphId, MAX_GRAPHS, MAX_NODES, NamedGraph, Problem,
    decode, encode,
};
use visual::graph::{
    Counters, EdgeRecord, FrameRecord, FrameRect, GraphData, GraphError, ImportError, Kind,
    NodeRecord, Pin, Position, Properties,
};

type Outcome = Result<(), Box<dyn std::error::Error>>;

#[derive(Debug)]
struct Failure(Problem);

impl std::fmt::Display for Failure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0.message())
    }
}

impl std::error::Error for Failure {}

fn graph(id: u32, name: &str) -> NamedGraph {
    NamedGraph {
        id: GraphId::new(id),
        name: name.into(),
        data: GraphData::default(),
    }
}

fn document(graphs: impl IntoIterator<Item = NamedGraph>) -> DocumentData {
    DocumentData::new(DocumentId::new(5), graphs.into_iter().collect())
}

fn text(document: &DocumentData) -> Result<String, Failure> {
    encode(document).map_err(|error| Failure(error.problem))
}

fn refused(result: Result<DocumentData, FormatError>) -> Option<Problem> {
    result.err().map(|error| error.problem)
}

#[test]
fn a_counter_that_follows_from_the_graphs_is_written_as_schema_one() -> Outcome {
    let original = document([graph(0, "Event Graph"), graph(4, "Death")]);
    assert_eq!(original.next_graph, 5);
    let written = text(&original)?;
    assert!(written.starts_with("frameworks-document 1\n"));
    assert!(!written.contains("graphs next"));
    assert_eq!(decode(&written), Ok(original));
    Ok(())
}

#[test]
fn a_deleted_identity_survives_saving_and_reopening() -> Outcome {
    let mut original = document([graph(0, "Event Graph")]);
    original.next_graph = 12;
    let written = text(&original)?;
    assert!(written.starts_with("frameworks-document 2\n"));
    assert!(written.contains("\ngraphs next=12\ngraph 0 "));
    let reopened = decode(&written).map_err(|error| Failure(error.problem))?;
    assert_eq!(reopened.next_graph, 12);
    assert_eq!(text(&reopened)?, written);
    Ok(())
}

#[test]
fn a_counter_that_could_reuse_an_identity_is_refused() -> Outcome {
    let mut original = document([graph(7, "Event Graph")]);
    original.next_graph = 12;
    let written = text(&original)?;
    for (from, to) in [
        ("next=12", "next=7"),
        ("next=12", "next=many"),
        ("graphs next=12\n", ""),
    ] {
        let altered = written.replacen(from, to, 1);
        assert_eq!(refused(decode(&altered)), Some(Problem::GraphCounter));
    }
    let last =
        text(&document([graph(0, "Event Graph")]))?.replacen("graph 0", "graph 4294967295", 1);
    assert_eq!(refused(decode(&last)), Some(Problem::GraphCounter));
    Ok(())
}

#[test]
fn the_writer_refuses_what_the_reader_would_refuse() {
    let many = (0..=MAX_GRAPHS as u32).map(|id| graph(id, "Graph"));
    let mut low = document([graph(3, "Event Graph")]);
    low.next_graph = 3;
    let mut heavy = document([graph(0, "Event Graph")]);
    for first in &mut heavy.graphs {
        let size = visual::graph::FrameRect::MAX_SIZE;
        let Ok(rect) =
            visual::graph::FrameRect::new(visual::graph::Position::new(0, 0), size, size)
        else {
            return;
        };
        let frame = visual::graph::FrameRecord {
            id: 0,
            rect,
            title: "Frame".into(),
            members: Vec::new(),
        };
        first.data.frames = std::iter::repeat_n(frame, visual::document::MAX_NODES + 1).collect();
    }
    let cases = [
        (document([]), Problem::EmptyDocument),
        (document(many), Problem::TooManyGraphs),
        (
            document([graph(1, "A"), graph(1, "B")]),
            Problem::DuplicateGraph,
        ),
        (document([graph(0, "")]), Problem::InvalidName),
        (document([graph(0, " padded ")]), Problem::InvalidName),
        (low, Problem::GraphCounter),
        (heavy, Problem::Import(ImportError::Capacity)),
    ];
    for (document, expected) in cases {
        assert_eq!(
            encode(&document).err().map(|error| error.problem),
            Some(expected)
        );
    }
}

#[test]
fn the_largest_admitted_graph_count_roundtrips() -> Outcome {
    let full = document((0..MAX_GRAPHS as u32).map(|id| {
        let mut name = String::from("Graph ");
        name.push_str(&id.to_string());
        graph(id, &name)
    }));
    assert_eq!(decode(&text(&full)?), Ok(full));
    Ok(())
}

fn numbered(count: u32) -> DocumentData {
    document((0..count).map(|id| graph(id, &["Graph ", &id.to_string()].concat())))
}

#[test]
fn a_class_holds_far_more_graphs_than_sixty_four() -> Outcome {
    let older = text(&numbered(64))?;
    assert!(older.starts_with("frameworks-document 1\n"));
    let many = numbered(200);
    let written = text(&many)?;
    assert!(written.starts_with("frameworks-document 22\n"));
    assert_eq!(decode(&written), Ok(many));
    let altered = written.replacen("frameworks-document 22", "frameworks-document 21", 1);
    assert_eq!(refused(decode(&altered)), Some(Problem::UnknownRecord));
    Ok(())
}

#[test]
fn graph_names_that_differ_only_in_case_are_refused_both_ways() -> Outcome {
    for (first, second) in [("Combat", "COMBAT"), ("Énergie", "éNERGIE"), ("ΔΩ", "δω")] {
        let ambiguous = document([graph(0, first), graph(1, second)]);
        assert_eq!(
            encode(&ambiguous).err().map(|error| error.problem),
            Some(Problem::NameTaken)
        );
        let written = text(&document([graph(0, first), graph(1, "Placeholder")]))?;
        let altered = written.replacen("Placeholder", second, 1);
        assert_eq!(refused(decode(&altered)), Some(Problem::NameTaken));
    }
    Ok(())
}

#[test]
fn distinct_unicode_names_round_trip_unnormalized() -> Outcome {
    // Precomposed and combining spellings are different names on purpose.
    let original = document([graph(0, "Caf\u{e9}"), graph(1, "Cafe\u{301}")]);
    assert_eq!(decode(&text(&original)?), Ok(original));
    Ok(())
}

fn node(id: usize, kind: Kind) -> NodeRecord {
    NodeRecord {
        id,
        kind,
        title: None,
        position: Position::new(0, 0),
        properties: Properties::default(),
        trigger: None,
        literal: None,
        given: visual::graph::Given::default(),
    }
}

fn with(data: GraphData) -> Option<Problem> {
    let mut only = graph(0, "Event Graph");
    only.data = data;
    let problem = encode(&document([only])).err()?.problem;
    Some(match problem {
        Problem::Broken(_, held) => Problem::Import(held.reason()),
        other => other,
    })
}

#[test]
fn a_snapshot_that_would_not_open_again_is_not_written() -> Outcome {
    let rect = FrameRect::new(Position::new(0, 0), 320, 200)
        .map_err(|error| Failure(Problem::Import(ImportError::Graph(error))))?;
    let counters = |nodes, edges, frames| Counters {
        nodes,
        edges,
        frames,
    };
    let import = |error| Some(Problem::Import(error));
    let pair = Vec::from([node(0, Kind::Add), node(1, Kind::Add)]);
    let edge = |id, from, to| EdgeRecord { id, from, to };

    let low = GraphData {
        counters: counters(1, 0, 0),
        nodes: pair.clone(),
        ..GraphData::default()
    };
    assert_eq!(with(low), import(ImportError::CounterTooLow));

    let unordered = GraphData {
        counters: counters(2, 0, 0),
        nodes: Vec::from([node(1, Kind::Add), node(0, Kind::Add)]),
        ..GraphData::default()
    };
    assert_eq!(with(unordered), import(ImportError::IdentityOrder));

    let wrong_pin = GraphData {
        counters: counters(2, 1, 0),
        nodes: pair.clone(),
        edges: Vec::from([edge(1, (0, Pin::Message), (1, Pin::Left))]),
        ..GraphData::default()
    };
    assert_eq!(
        with(wrong_pin),
        import(ImportError::Graph(GraphError::InvalidPin))
    );

    let cycle = GraphData {
        counters: counters(2, 2, 0),
        nodes: pair.clone(),
        edges: Vec::from([
            edge(1, (0, Pin::Result), (1, Pin::Left)),
            edge(2, (1, Pin::Result), (0, Pin::Left)),
        ]),
        ..GraphData::default()
    };
    assert_eq!(
        with(cycle),
        import(ImportError::Graph(GraphError::DataCycle))
    );

    let stray = GraphData {
        counters: counters(2, 0, 1),
        nodes: pair,
        frames: Vec::from([FrameRecord {
            id: 0,
            title: "Stray".into(),
            rect,
            members: Vec::from([5]),
        }]),
        ..GraphData::default()
    };
    assert_eq!(with(stray), import(ImportError::MissingMember));

    let oversized = GraphData {
        counters: counters(MAX_NODES + 1, 0, 0),
        ..GraphData::default()
    };
    assert_eq!(with(oversized), import(ImportError::Capacity));
    Ok(())
}

#[test]
fn empty_and_incomplete_programs_are_written() {
    assert_eq!(with(GraphData::default()), None);
    let unconnected = GraphData {
        counters: Counters {
            nodes: 2,
            edges: 0,
            frames: 0,
        },
        nodes: Vec::from([node(0, Kind::Branch), node(1, Kind::Subtract)]),
        ..GraphData::default()
    };
    assert_eq!(with(unconnected), None);
}
