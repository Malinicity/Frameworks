//! Persistable authoring documents and their declarative text format.
//!
//! This module performs no IO. Storage adapters supply and consume text.

mod decode;
mod encode;
mod names;

pub use decode::decode;
pub use encode::encode;

use crate::graph::{GraphData, ImportError};

/// Newest schema this build reads. Schema 2 adds the graph identity counter;
/// a document whose counter follows from its graphs is still written as 1.
pub const SCHEMA_VERSION: u32 = 2;
const IMPLIED_COUNTER_SCHEMA: u32 = 1;
pub const CATALOG_VERSION: u32 = 1;
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_GRAPHS: usize = 64;
/// Identity capacity of one graph, shared with the live editing session.
pub const MAX_NODES: usize = 16_384;
// A frame line lists its members, so it bounds the longest admitted line.
const MAX_LINE: usize = 256 * 1024;
const MAX_EDGES: usize = MAX_NODES * 2;

/// Persistent identity of a document, independent of its path and sessions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DocumentId(u128);

impl DocumentId {
    pub const fn new(value: u128) -> Self {
        Self(value)
    }

    pub const fn number(self) -> u128 {
        self.0
    }
}

/// Persistent identity of a graph within its document.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct GraphId(u32);

impl GraphId {
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    pub const fn number(self) -> u32 {
        self.0
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NamedGraph {
    pub id: GraphId,
    pub name: Box<str>,
    pub data: GraphData,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DocumentData {
    pub id: DocumentId,
    /// The next graph identity to assign. Deleted identities stay below it.
    pub next_graph: u32,
    pub graphs: Vec<NamedGraph>,
}

impl DocumentData {
    pub fn new(id: DocumentId, graphs: Vec<NamedGraph>) -> Self {
        let next_graph = match graphs.iter().map(|graph| graph.id.number()).max() {
            Some(highest) => highest.saturating_add(1),
            None => 0,
        };
        Self {
            id,
            next_graph,
            graphs,
        }
    }

    /// The schema this content is written in.
    pub fn schema(&self) -> u32 {
        if implied_counter(&self.graphs) == Some(self.next_graph) {
            IMPLIED_COUNTER_SCHEMA
        } else {
            SCHEMA_VERSION
        }
    }
}

/// The counter a schema 1 document implies. `None` once identities are exhausted.
fn implied_counter(graphs: &[NamedGraph]) -> Option<u32> {
    match graphs.iter().map(|graph| graph.id.number()).max() {
        Some(highest) => highest.checked_add(1),
        None => Some(0),
    }
}

/// A graph name as the format admits it: trimmed, 1–80 characters.
pub fn valid_graph_name(name: &str) -> bool {
    name.trim() == name && !name.is_empty() && name.chars().count() <= 80
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Problem {
    TooLarge,
    LineTooLong,
    NotADocument,
    NewerSchema,
    NewerCatalog,
    Truncated,
    UnknownRecord,
    UnknownName,
    Malformed,
    InvalidName,
    TooManyGraphs,
    DuplicateGraph,
    /// The graph counter does not exceed every graph identity.
    GraphCounter,
    EmptyDocument,
    MisplacedLayout,
    TrailingContent,
    Exhausted,
    Import(ImportError),
}

impl Problem {
    pub const fn message(self) -> &'static str {
        match self {
            Self::TooLarge => "The file exceeds the 32 MiB document limit.",
            Self::LineTooLong => "A line exceeds the admitted length.",
            Self::NotADocument => "This is not a Frameworks document.",
            Self::NewerSchema => "The document uses a newer schema. Update Frameworks to open it.",
            Self::NewerCatalog => {
                "The document uses a newer node catalog. Update Frameworks to open it."
            }
            Self::Truncated => "The document ends before its closing record.",
            Self::UnknownRecord => "The document contains a record this version does not know.",
            Self::UnknownName => {
                "The document names a node kind, pin or target this version does not know."
            }
            Self::Malformed => "A record is malformed.",
            Self::InvalidName => "A graph name must contain 1–80 characters.",
            Self::TooManyGraphs => "The document contains more than 64 graphs.",
            Self::DuplicateGraph => "Two graphs share one identity.",
            Self::GraphCounter => "The graph identity counter is missing or too low.",
            Self::EmptyDocument => "The document contains no graphs.",
            Self::MisplacedLayout => "Every node needs exactly one placement, in identity order.",
            Self::TrailingContent => "The document continues after its closing record.",
            Self::Exhausted => "Not enough memory is available for the document.",
            Self::Import(error) => error.message(),
        }
    }
}

/// A rejected document, with the one-based line that caused it. Line zero
/// refers to the document as a whole.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FormatError {
    pub line: usize,
    pub problem: Problem,
}

impl FormatError {
    pub const fn new(line: usize, problem: Problem) -> Self {
        Self { line, problem }
    }
}
