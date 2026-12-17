//! Graph identity counter and the symmetry between writing and reading.

use visual::document::{
    DocumentData, DocumentId, FormatError, GraphId, MAX_GRAPHS, NamedGraph, Problem, decode, encode,
};
use visual::graph::{GraphData, ImportError};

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
    let full = document((0..MAX_GRAPHS as u32).map(|id| graph(id, "Graph")));
    assert_eq!(decode(&text(&full)?), Ok(full));
    Ok(())
}
