//! The authority over one authored document: its graphs, its declarations and
//! the single history that orders every change to them.
//!
//! It performs no IO and knows nothing about files, windows or selection. The
//! editor and headless tests change a document through these same commands.

mod actions;
mod borrowing;
mod bound_names;
mod carry;
mod classes;
mod contents;
mod diagnostics;
mod editing;
mod error;
mod expand;
mod express;
mod extract;
mod formula;
mod functions;
mod game;
mod graphs;
mod history;
mod imports;
mod interfaces;
mod lending;
mod macros;
mod merging;
mod named;
mod natives;
mod overrides;
mod paste;
mod place;
mod plan;
mod promises;
mod references;
mod refresh;
mod removal;
mod replacing;
mod retarget;
mod stated;
mod taken;
mod types;
mod variables;

pub use carry::Copied;
pub use diagnostics::{Code, Diagnostic, Severity};
pub use editing::Editing;
pub use error::{FormulaError, SelectionError, StructureError};
pub use history::{HISTORY_STEPS, STRUCTURE_STEPS};
pub use imports::{ImportedClass, MAX_DOCUMENTS, Member, MemberKind};
pub use interfaces::Interface;
pub use lending::Loans;
pub use named::{Renaming, across, uses};
pub use natives::{Drift, Usage, Use};
pub use overrides::Inherited;
pub use place::{Asset, Placing, Whose};
pub use plan::{
    CaseDraft, Cell, Extraction, Impact, Outcome, Plan, PortDraft, Refactor, TunnelDraft,
};
pub use references::{Reference, Referent, Role};
pub use refresh::Retake;
pub use replacing::replacements;

use crate::document::{DocumentData, DocumentId, GraphId, MAX_GRAPHS, NamedGraph};
use crate::graph::{
    Counters, Fragment, GraphError, ImportError, Kind, NodeId, NodeTemplate, Nominals, Position,
    Session,
};
use crate::semantic::Symbols;
use history::Step;
use std::sync::Arc;

/// Node slots reserved for each graph session.
pub const NODE_RESERVE: usize = crate::document::MAX_NODES;
/// Reversible edits one graph session holds.
pub const HISTORY_RESERVE: usize = 4_096;

/// What a graph contributes to the persisted bytes: its content, named by the
/// session's history token, and its allocation high-water marks, which undo
/// deliberately leaves raised.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct Mark {
    content: u64,
    counters: Counters,
}

impl Mark {
    fn of(session: &Session) -> Self {
        Self {
            content: session.content(),
            counters: session.counters(),
        }
    }
}

/// One opening of a document. It is never stored, and two openings of the same
/// bytes are different.
#[derive(Clone, Debug)]
pub struct SessionIdentity(Arc<()>);

impl PartialEq for SessionIdentity {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for SessionIdentity {}

/// Exact identity of a document's persistable state. Two equal versions of one
/// document serialize to the same bytes; a receipt or a draft of one says
/// nothing about another. Temporal revisions and files are not part of it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Version {
    structure: u64,
    next_graph: u32,
    next_symbol: u32,
    graphs: Vec<(GraphId, Mark)>,
}

struct Slot {
    id: GraphId,
    name: Box<str>,
    session: Session,
}

pub struct Authoring {
    id: DocumentId,
    /// Which opening of the document this is. Two values restored from the
    /// same bytes share every persistent identity and counter, and differ
    /// only here. It is never stored, and whatever holds a clone keeps the
    /// address from being reused.
    instance: Arc<()>,
    /// The stamp of the newest change to what the program means.
    semantic_stamp: u64,
    slots: Vec<Slot>,
    symbols: Symbols,
    /// The next graph identity. It only grows, so identities are never reused.
    next_graph: u32,
    /// The next identity for a declaration or a port. It only grows.
    next_symbol: u32,
    /// Token of everything that is not inside a graph session: the set, order
    /// and names of graphs, and the declarations.
    structure: u64,
    next_token: u64,
    /// Advances with every accepted change, including undo and redo.
    stamp: u64,
    history: Vec<Step>,
    cursor: usize,
}

impl Authoring {
    /// A document over `graphs`, identified in order. It may start without
    /// any; it cannot be written until it has one.
    pub fn new(
        id: DocumentId,
        graphs: impl IntoIterator<Item = (Box<str>, Session)>,
    ) -> Result<Self, StructureError> {
        let mut authoring = Self::empty(id)?;
        for (name, session) in graphs {
            authoring.admit_name(&name, None)?;
            if authoring.slots.len() == MAX_GRAPHS {
                return Err(StructureError::TooManyGraphs);
            }
            let id = GraphId::new(authoring.next_graph);
            authoring.next_graph += 1;
            authoring.slots.push(Slot { id, name, session });
        }
        Ok(authoring)
    }

    fn empty(id: DocumentId) -> Result<Self, GraphError> {
        let mut history = Vec::new();
        history
            .try_reserve_exact(HISTORY_STEPS)
            .map_err(|_| GraphError::Capacity)?;
        Ok(Self {
            id,
            instance: Arc::new(()),
            semantic_stamp: 0,
            slots: Vec::new(),
            symbols: Symbols::default(),
            next_graph: 0,
            next_symbol: 0,
            structure: 0,
            next_token: 0,
            stamp: 0,
            history,
            cursor: 0,
        })
    }

    pub fn restore(data: &DocumentData) -> Result<Self, ImportError> {
        data.admit_graphs()?;
        let name_of = |id: GraphId| {
            let graph = data.graphs.iter().find(|graph| graph.id == id);
            graph.map(|graph| &*graph.name)
        };
        data.symbols
            .admit(name_of, data.next_symbol)
            .map_err(ImportError::Declarations)?;
        let nominals = data.symbols.nominals();
        let mut slots = Vec::new();
        slots
            .try_reserve_exact(data.graphs.len())
            .map_err(|_| ImportError::Capacity)?;
        for graph in &data.graphs {
            let session = session(data, graph, &nominals)?;
            slots.push(Slot {
                id: graph.id,
                name: graph.name.clone(),
                session,
            });
        }
        Ok(Self {
            slots,
            symbols: data.symbols.clone(),
            next_graph: data.next_graph,
            next_symbol: data.next_symbol,
            ..Self::empty(data.id)?
        })
    }

    pub const fn id(&self) -> DocumentId {
        self.id
    }

    pub const fn symbols(&self) -> &Symbols {
        &self.symbols
    }

    /// Whether any graph was created, renamed or removed, or any declaration
    /// changed, since this value was built.
    pub const fn restructured(&self) -> bool {
        self.structure != 0
    }

    /// This opening of the document and the newest change to what it means.
    /// Moving nodes, titles, frames and breakpoints change neither.
    pub fn build_identity(&self) -> (SessionIdentity, u64) {
        (
            SessionIdentity(Arc::clone(&self.instance)),
            self.semantic_stamp,
        )
    }

    /// Changes whenever anything about the document may have changed. Cached
    /// projections and prepared plans compare it.
    pub const fn stamp(&self) -> u64 {
        self.stamp
    }

    pub fn graphs(&self) -> impl Iterator<Item = (GraphId, &str)> {
        self.slots.iter().map(|slot| (slot.id, &*slot.name))
    }

    pub fn name(&self, graph: GraphId) -> Option<&str> {
        self.slot(graph).map(|slot| &*slot.name)
    }

    pub fn session(&self, graph: GraphId) -> Option<&Session> {
        self.slot(graph).map(|slot| &slot.session)
    }

    fn slot(&self, graph: GraphId) -> Option<&Slot> {
        self.slots.iter().find(|slot| slot.id == graph)
    }

    fn slot_mut(&mut self, graph: GraphId) -> Result<&mut Slot, GraphError> {
        self.slots
            .iter_mut()
            .find(|slot| slot.id == graph)
            .ok_or(GraphError::StaleRevision)
    }

    pub fn version(&self) -> Version {
        let mut version = Version::default();
        self.record(&mut version);
        version
    }

    /// Copy the current identity into `version`, reusing its storage.
    pub fn record(&self, version: &mut Version) {
        version.structure = self.structure;
        version.next_graph = self.next_graph;
        version.next_symbol = self.next_symbol;
        version.graphs.clear();
        let marks = self
            .slots
            .iter()
            .map(|slot| (slot.id, Mark::of(&slot.session)));
        version.graphs.extend(marks);
    }

    /// Whether the document still holds exactly `version`. Allocates nothing.
    pub fn is_at(&self, version: &Version) -> bool {
        version.structure == self.structure
            && version.next_graph == self.next_graph
            && version.next_symbol == self.next_symbol
            && version.graphs.len() == self.slots.len()
            && self
                .slots
                .iter()
                .zip(&version.graphs)
                .all(|(slot, (id, mark))| slot.id == *id && Mark::of(&slot.session) == *mark)
    }

    pub fn snapshot(&self) -> Result<DocumentData, GraphError> {
        let mut graphs = Vec::new();
        graphs
            .try_reserve_exact(self.slots.len())
            .map_err(|_| GraphError::Capacity)?;
        for slot in &self.slots {
            graphs.push(NamedGraph {
                id: slot.id,
                name: slot.name.clone(),
                data: slot.session.snapshot()?,
            });
        }
        Ok(DocumentData {
            id: self.id,
            next_graph: self.next_graph,
            next_symbol: self.next_symbol,
            symbols: self.symbols.clone(),
            graphs,
        })
    }

    /// Add a node of any kind to `graph`, resolving a reference to a
    /// declaration and refusing one that is not visible from there.
    pub fn place(
        &mut self,
        graph: GraphId,
        kind: Kind,
        position: Position,
    ) -> Result<Option<NodeId>, GraphError> {
        self.admit_kind(kind, graph)?;
        let template = if kind.is_resolved() {
            let resolved = self.symbols.contract(kind, |id| self.name(id));
            let contract = resolved.ok_or(GraphError::Unresolved)?;
            Some(NodeTemplate::resolved(kind, position, contract))
        } else {
            None
        };
        self.record_edit(graph, |session| {
            let edit = match template {
                Some(template) => crate::graph::Edit::Paste(template, position),
                None => crate::graph::Edit::Add(kind, position),
            };
            session.apply(session.revision(), edit)
        })
    }

    /// Paste a fragment copied from document `origin`. References are admitted
    /// only into the document that declares them, and only where visible.
    pub fn paste(
        &mut self,
        graph: GraphId,
        origin: DocumentId,
        fragment: &Fragment,
        position: Position,
    ) -> Result<Vec<NodeId>, GraphError> {
        if self.is_borrowed(graph) {
            return Err(GraphError::DeclaredElsewhere);
        }
        for kind in fragment.kinds() {
            if kind.mentions().next().is_some() && origin != self.id {
                return Err(GraphError::Unresolved);
            }
            self.admit_kind(kind, graph)?;
        }
        if fragment.kinds().any(|kind| self.owns_body(kind)) {
            let pasted = self.paste_with_bodies(graph, fragment, position);
            return pasted.map_err(|error| match error {
                StructureError::Graph(error) => error,
                _ => GraphError::Unresolved,
            });
        }
        let mut current = fragment.clone();
        let symbols = &self.symbols;
        current.resolve(|kind| symbols.contract(kind, |id| self.name(id)));
        self.record_edit(graph, |session| {
            session.paste_fragment(session.revision(), &current, position)
        })
    }

    /// Whether a node of `kind` may be added to `graph`: what it refers to is
    /// visible there, and a use of a macro would not contain itself.
    fn admit_kind(&self, kind: Kind, graph: GraphId) -> Result<(), GraphError> {
        self.symbols.visible(kind, graph)?;
        let Kind::Expand(used) = kind else {
            return Ok(());
        };
        let mut body = self.symbols.macro_of(graph);
        while let Some(item) = body {
            if diagnostics::expands(self, used, item.id) {
                return Err(GraphError::Recursive);
            }
            body = item.parent.and_then(|parent| self.symbols.macro_of(parent));
        }
        Ok(())
    }

    /// What tells one set of declarations, of the document as it is open, from
    /// another. What is inside of the graphs does not change it.
    pub const fn declared(&self) -> u64 {
        self.structure
    }

    /// Re-derive the contracts of every node that refers to a declaration.
    fn refresh(&mut self) {
        let names: Vec<(GraphId, Box<str>)> = self
            .slots
            .iter()
            .map(|slot| (slot.id, slot.name.clone()))
            .collect();
        let symbols = &self.symbols;
        let nominals = symbols.nominals();
        for slot in &mut self.slots {
            let resolve = |kind| {
                symbols.contract(kind, |id| {
                    let found = names.iter().find(|(candidate, _)| *candidate == id);
                    found.map(|(_, name)| &**name)
                })
            };
            slot.session.refresh(resolve, &nominals);
        }
    }
}

/// The editing session of one stored graph, admitted against the declarations
/// of its document.
pub(crate) fn session(
    data: &DocumentData,
    graph: &NamedGraph,
    nominals: &Arc<Nominals>,
) -> Result<Session, ImportError> {
    let name_of = |id: GraphId| {
        let held = data.graphs.iter().find(|held| held.id == id);
        held.map(|held| &*held.name)
    };
    let resolve = |kind| data.symbols.contract(kind, name_of);
    Session::restore_with(
        &graph.data,
        NODE_RESERVE,
        HISTORY_RESERVE,
        resolve,
        nominals,
    )
}
