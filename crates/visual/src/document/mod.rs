//! Persistable authoring documents and their declarative text format.
//!
//! This module performs no IO. Storage adapters supply and consume text.

mod decode;
mod encode;
mod merge;
mod names;
mod values;

pub use merge::{
    Conflict, Difference, Edited, Loss, MergeError, Proposal, Reason, Side, Subject, differences,
};

pub use decode::decode;
pub use encode::encode;

use crate::graph::{GraphData, ImportError, Kind, Literal, MAX_EDGES, Pin, SymbolId};
use crate::semantic::{Purity, Scope, Symbols, Visibility};

/// Newest schema this build reads. Schema 2 adds the graph identity counter,
/// schema 3 adds declarations and typed literals, schema 4 adds nominal types,
/// collections, signals, classes and macros, schema 5 admits execution paths
/// that join at one input, and schema 6 admits collections inside collections.
/// Content is written in the oldest schema that can hold it.
pub const SCHEMA_VERSION: u32 = 7;
const ADDRESSED_SCHEMA: u32 = 7;
const NESTED_SCHEMA: u32 = 6;
const JOINED_SCHEMA: u32 = 5;
const EXTENDED_SCHEMA: u32 = 4;
const SEMANTIC_SCHEMA: u32 = 3;
const COUNTER_SCHEMA: u32 = 2;
const IMPLIED_COUNTER_SCHEMA: u32 = 1;
pub const CATALOG_VERSION: u32 = 1;
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_GRAPHS: usize = 64;
/// Identity capacity of one graph, shared with the live editing session.
pub const MAX_NODES: usize = 16_384;
// A frame line lists its members, so it bounds the longest admitted line.
const MAX_LINE: usize = 256 * 1024;

/// What a document of one schema is allowed to say when it is read.
#[derive(Clone, Copy, Debug)]
struct Dialect(u32);

impl Dialect {
    const fn semantic(self) -> bool {
        self.0 >= SEMANTIC_SCHEMA
    }

    const fn extended(self) -> bool {
        self.0 >= EXTENDED_SCHEMA
    }

    /// Whether nodes can be given the object whose member they use.
    const fn addresses(self) -> bool {
        self.0 >= ADDRESSED_SCHEMA
    }

    /// Whether imports carry the members taken of their classes.
    const fn interfaces(self) -> bool {
        self.0 >= NESTED_SCHEMA
    }

    /// How many collections one type of this schema holds inside one another.
    const fn collections(self) -> usize {
        if self.0 >= NESTED_SCHEMA {
            crate::graph::MAX_COLLECTIONS
        } else {
            1
        }
    }
}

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

    /// The schema this content is written in.
    pub fn schema(&self) -> u32 {
        if self.addresses_instances() {
            ADDRESSED_SCHEMA
        } else if self.nests_collections()
            || self.takes_members()
            || self.declares_purity()
            || self.routes_by_type()
        {
            NESTED_SCHEMA
        } else if self.joins_paths() {
            JOINED_SCHEMA
        } else if self.is_extended() {
            EXTENDED_SCHEMA
        } else if self.is_semantic() {
            SEMANTIC_SCHEMA
        } else if implied_counter(&self.graphs) == Some(self.next_graph) {
            IMPLIED_COUNTER_SCHEMA
        } else {
            COUNTER_SCHEMA
        }
    }

    /// Whether a node is given the object whose member it uses.
    fn addresses_instances(&self) -> bool {
        self.graphs.iter().any(|graph| {
            let mut edges = graph.data.edges.iter();
            edges.any(|edge| edge.to.1 == Pin::Target)
        })
    }

    fn declares_purity(&self) -> bool {
        let mut functions = self.symbols.functions.iter();
        functions.any(|function| function.purity != Purity::Impure)
    }

    fn routes_by_type(&self) -> bool {
        self.graphs.iter().any(|graph| {
            let mut nodes = graph.data.nodes.iter();
            nodes.any(|node| matches!(node.kind, Kind::Relay(_)))
        })
    }

    /// Whether an import holds anything taken of its class.
    fn takes_members(&self) -> bool {
        let mut imports = self.symbols.imports.iter();
        imports.any(|item| {
            !(item.lineage.is_empty() && item.members.is_empty() && item.withheld.is_empty())
        })
    }

    /// Whether a type or a value anywhere in the document holds a collection
    /// inside a collection.
    fn nests_collections(&self) -> bool {
        let typed = |kind: Kind| match kind {
            Kind::Literal(ty) | Kind::Collection(_, ty) | Kind::Relay(Some(ty)) => ty.nests(),
            _ => false,
        };
        self.symbols.each_default().any(Literal::nests)
            || self.graphs.iter().any(|graph| {
                graph.data.nodes.iter().any(|node| {
                    typed(node.kind) || node.literal.as_ref().is_some_and(Literal::nests)
                })
            })
    }

    /// Whether several connections arrive at one input. Only an execution
    /// input admits that.
    fn joins_paths(&self) -> bool {
        self.graphs.iter().any(|graph| {
            let edges = graph.data.edges.iter();
            let mut arrivals: Vec<_> = edges.map(|edge| edge.to).collect();
            arrivals.sort_unstable();
            let mut pairs = arrivals.windows(2);
            pairs.any(|pair| matches!(pair, [first, second] if first == second))
        })
    }

    fn is_extended(&self) -> bool {
        let symbols = &self.symbols;
        let declared = !(symbols.structures.is_empty()
            && symbols.enumerations.is_empty()
            && symbols.signals.is_empty()
            && symbols.classes.is_empty()
            && symbols.imports.is_empty()
            && symbols.macros.is_empty());
        let member = symbols.variables.iter().any(|variable| {
            matches!(variable.scope, Scope::Class(_)) || variable.visibility != Visibility::Public
        });
        let function = symbols.functions.iter().any(|function| {
            function.owner.is_some()
                || function.overrides.is_some()
                || function.visibility != Visibility::Public
        });
        let older = |kind: Kind| match kind {
            Kind::Literal(ty) => ty.is_primitive(),
            Kind::Merge | Kind::Relay(_) => false,
            Kind::Get(_) | Kind::Set(_) | Kind::Call(_) | Kind::Entry(_) | Kind::Return(_) => true,
            other => !other.is_resolved(),
        };
        declared
            || member
            || function
            || !symbols.each_default().all(Literal::is_scalar)
            || self
                .graphs
                .iter()
                .any(|graph| !graph.data.nodes.iter().all(|node| older(node.kind)))
    }

    fn is_semantic(&self) -> bool {
        let typed = |kind: Kind| !Kind::ALL.contains(&kind);
        self.next_symbol > 0
            || !self.symbols.is_empty()
            || self
                .graphs
                .iter()
                .any(|graph| graph.data.nodes.iter().any(|node| typed(node.kind)))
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

/// The counter a schema 1 document implies. `None` once identities are exhausted.
fn implied_counter(graphs: &[NamedGraph]) -> Option<u32> {
    match graphs.iter().map(|graph| graph.id.number()).max() {
        Some(highest) => highest.checked_add(1),
        None => Some(0),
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
            Self::NameTaken => "Two graphs have the same name, ignoring case.",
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
