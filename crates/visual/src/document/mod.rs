//! Persistable authoring documents and their declarative text format.
//!
//! This module performs no IO. Storage adapters supply and consume text.

mod connections;
mod decode;
mod dialect;
mod encode;
mod explain;
mod merge;
mod names;
mod values;
mod words;

pub use words::{read_content, read_kind, read_pin, read_structure, read_type};

pub use merge::{
    Conflict, Difference, Edited, Loss, MergeError, Proposal, Reason, Side, Subject, differences,
};

pub use decode::decode;
pub use dialect::SCHEMA_VERSION;
pub use encode::{declaration_records, encode};
pub use explain::explain;

/// A typed value as a document writes it, on its own.
pub fn literal_text(value: &crate::graph::Literal) -> String {
    let mut out = String::new();
    values::write_typed(value, &mut out);
    out
}

/// The word a document names the kind of a node with. Unlike a title it does
/// not change. `kept` holds the words of what this version does not know.
pub fn kind_word(kind: crate::graph::Kind, kept: &crate::semantic::Unknown) -> Option<String> {
    if let crate::graph::Kind::Unknown(id) = kind {
        return kept.word(id).map(String::from);
    }
    let mut out = String::new();
    names::write_kind(kind, &mut out).then_some(out)
}

/// The word a document names a pin with.
pub fn pin_word(pin: Pin, kept: &crate::semantic::Unknown) -> Option<String> {
    if let Pin::Word(id) = pin {
        return kept.pin(id).map(String::from);
    }
    let mut out = String::new();
    names::write_pin(pin, &mut out).then_some(out)
}

/// The word a document names a data type with.
pub fn type_word(ty: crate::graph::DataType) -> String {
    let mut out = String::new();
    values::write_type(ty, &mut out);
    out
}

/// The typed value written as `text`.
pub fn read_literal(text: &str) -> Option<crate::graph::Literal> {
    let mut line = decode::Lines::over(text).required().ok()?;
    let value = values::read_typed(&mut line, Dialect(SCHEMA_VERSION)).ok()?;
    line.finish().ok()?;
    value.admit().ok()?;
    Some(value)
}

use dialect::{CONTROLS_SCHEMA, Dialect, IMPLIED_COUNTER_SCHEMA, ROOMY_SCHEMA, SEMANTIC_SCHEMA};

use crate::graph::{GraphData, ImportError, MAX_EDGES, Pin, SymbolId};
use crate::semantic::{Settings, Symbols};

pub const CATALOG_VERSION: u32 = 1;
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
/// One graph for each declaration a document may hold. A class sets no smaller
/// bound of its own.
pub const MAX_GRAPHS: usize = graph_limit!();

/// [`MAX_GRAPHS`] as the literal that messages are joined from.
macro_rules! graph_limit {
    () => {
        4096
    };
}
pub(crate) use graph_limit;
const _: () = assert!(MAX_GRAPHS == crate::semantic::MAX_SYMBOLS);
/// Identity capacity of one graph, shared with the live editing session.
pub const MAX_NODES: usize = 16_384;
// A frame line lists its members, so it bounds the longest admitted line.
const MAX_LINE: usize = 256 * 1024;

/// Persistent identity of a document, independent of its path and sessions.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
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
    /// The next identity for a declaration or a port.
    pub next_symbol: u32,
    pub symbols: Symbols,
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
            next_symbol: 0,
            symbols: Symbols::default(),
            graphs,
        }
    }

    /// Whether no work was put in it: no declaration, no node, edge or frame,
    /// and no setting beyond the library name a new document is given.
    pub fn holds_nothing(&self) -> bool {
        let unnamed = Settings {
            library: None,
            ..self.symbols.settings.clone()
        };
        let mut graphs = self.graphs.iter().map(|graph| &graph.data);
        self.symbols.is_empty()
            && self.symbols.unknown.is_empty()
            && unnamed.is_default()
            && graphs.all(|graph| {
                graph.nodes.is_empty() && graph.edges.is_empty() && graph.frames.is_empty()
            })
    }

    /// Whether this document could be written and read back. Incomplete
    /// programs are admitted; nothing is changed to make one fit.
    pub(crate) fn admit(&self) -> Result<(), Problem> {
        encode::admit(self).map_err(|error| error.problem)
    }

    /// The invariants of the graph list itself: at least one graph, no more
    /// than a document holds, unique identities below the counter and unique
    /// valid names. Writing and materializing both ask here.
    pub(crate) fn admit_graphs(&self) -> Result<(), ImportError> {
        if self.graphs.is_empty() {
            return Err(ImportError::EmptyDocument);
        }
        if self.graphs.len() > MAX_GRAPHS {
            return Err(ImportError::TooManyGraphs);
        }
        for (index, graph) in self.graphs.iter().enumerate() {
            if !valid_graph_name(&graph.name) {
                return Err(ImportError::GraphName);
            }
            for other in self.graphs.iter().take(index) {
                if other.id == graph.id {
                    return Err(ImportError::DuplicateGraph);
                }
                if same_name(&other.name, &graph.name) {
                    return Err(ImportError::GraphName);
                }
            }
            if graph.id.number() >= self.next_graph {
                return Err(ImportError::GraphCounter);
            }
        }
        Ok(())
    }

    /// The invariants that span declarations and graphs. A reference to a
    /// declaration that is gone is admitted and diagnosed, but its identity
    /// must already be spent so that no later declaration can capture it.
    fn admit_declarations(&self) -> Result<(), Problem> {
        let name_of = |id: GraphId| {
            let graph = self.graphs.iter().find(|graph| graph.id == id);
            graph.map(|graph| &*graph.name)
        };
        self.symbols
            .admit(name_of, self.next_symbol)
            .map_err(|error| Problem::Import(ImportError::Declarations(error)))?;
        let spent = |id: SymbolId| id.number() < self.next_symbol;
        let port = |pin: Pin| match pin {
            Pin::Port(id) => spent(id),
            _ => true,
        };
        for graph in &self.graphs {
            let nodes = graph.data.nodes.iter();
            let kinds = nodes.flat_map(|node| node.kind.mentions()).all(spent);
            let pins = graph
                .data
                .edges
                .iter()
                .all(|edge| port(edge.from.1) && port(edge.to.1));
            if !kinds || !pins {
                let low = crate::semantic::SymbolError::CounterTooLow;
                return Err(Problem::Import(ImportError::Declarations(low)));
            }
        }
        Ok(())
    }
}

/// A name as the format admits it for graphs: trimmed, 1–80 characters.
pub fn valid_graph_name(name: &str) -> bool {
    name.trim() == name && !name.is_empty() && name.chars().count() <= 80
}

/// Whether two names collide. Names are compared character by character in
/// lowercase, without any other normalization, so two that read alike on a
/// tab or in a list cannot coexist. Allocates nothing.
pub fn same_name(first: &str, second: &str) -> bool {
    first
        .chars()
        .flat_map(char::to_lowercase)
        .eq(second.chars().flat_map(char::to_lowercase))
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
    UnknownTooLarge,
    InvalidName,
    TooManyGraphs,
    DuplicateGraph,
    NameTaken,
    /// The graph counter does not exceed every graph identity.
    GraphCounter,
    EmptyDocument,
    MisplacedLayout,
    TrailingContent,
    Exhausted,
    Import(ImportError),
    /// A connection of this graph, or a cycle of them.
    Broken(GraphId, ImportError),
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
            Self::UnknownTooLarge => {
                "A node this version does not know takes more than the 4 KiB that can be kept."
            }
            Self::InvalidName => "A graph name must contain 1–80 characters.",
            Self::TooManyGraphs => concat!(
                "The document contains more than ",
                graph_limit!(),
                " graphs."
            ),
            Self::DuplicateGraph => "Two graphs share one identity.",
            Self::NameTaken => "Two graphs have the same name, ignoring case.",
            Self::GraphCounter => "The graph identity counter is missing or too low.",
            Self::EmptyDocument => "The document contains no graphs.",
            Self::MisplacedLayout => "Every node needs exactly one placement, in identity order.",
            Self::TrailingContent => "The document continues after its closing record.",
            Self::Exhausted => "Not enough memory is available for the document.",
            Self::Import(error) | Self::Broken(_, error) => error.message(),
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
