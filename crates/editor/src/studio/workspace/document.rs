//! One open document: persistent identity, its graph sessions and its file binding.

mod structure;

pub use structure::StructureError;

use super::{GraphTab, HISTORY_RESERVE, NODE_RESERVE};
use crate::storage::{self, Base};
use std::path::{Path, PathBuf};
use visual::document::{DocumentData, DocumentId, GraphId, NamedGraph};
use visual::graph::{GraphError, ImportError, Revision, Session};

/// Exact identity of a document's persistable state: the structure token and
/// the content token of every graph, in document order.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Version {
    structure: u64,
    graphs: Vec<(GraphId, u64)>,
}

/// The file a document is saved to and the content last seen there.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Binding {
    pub path: PathBuf,
    pub base: Base,
}

struct Slot {
    id: GraphId,
    name: Box<str>,
    session: Session,
    /// Content token of this graph in the last written snapshot.
    saved: u64,
    baseline: Revision,
}

impl Slot {
    fn new(id: GraphId, name: Box<str>, session: Session) -> Self {
        Self {
            id,
            name,
            saved: session.content(),
            baseline: session.revision(),
            session,
        }
    }
}

pub struct Document {
    key: u64,
    id: DocumentId,
    name: String,
    binding: Option<Binding>,
    slots: Vec<Slot>,
    /// Token of the current set, order and names of graphs.
    structure: u64,
    saved_structure: u64,
    next_token: u64,
    /// The next graph identity. It only grows, so identities are never reused.
    next_graph: u32,
    history: Vec<structure::Step>,
    cursor: usize,
    /// Content that exists only in memory or in a recovery draft.
    unwritten: bool,
    sample: bool,
}

impl Document {
    pub(super) fn assemble(
        key: u64,
        name: String,
        graphs: impl IntoIterator<Item = (Box<str>, Session)>,
        sample: bool,
    ) -> Self {
        let mut next_graph: u32 = 0;
        let slots: Vec<Slot> = graphs
            .into_iter()
            .map(|(name, session)| {
                let id = GraphId::new(next_graph);
                next_graph = next_graph.saturating_add(1);
                Slot::new(id, name, session)
            })
            .collect();
        Self {
            key,
            id: storage::new_identity(),
            name,
            binding: None,
            next_graph,
            slots,
            structure: 0,
            saved_structure: 0,
            next_token: 0,
            history: Vec::new(),
            cursor: 0,
            unwritten: false,
            sample,
        }
    }

    pub(super) fn untitled(key: u64, number: u32) -> Result<Self, GraphError> {
        let mut name = String::from("Untitled ");
        name.push_str(&number.to_string());
        let session = Session::new(NODE_RESERVE, HISTORY_RESERVE)?;
        Ok(Self::assemble(
            key,
            name,
            [("Event Graph".into(), session)],
            false,
        ))
    }

    pub(super) fn restore(
        key: u64,
        data: &DocumentData,
        name: String,
        binding: Option<Binding>,
    ) -> Result<Self, ImportError> {
        let mut slots = Vec::new();
        slots
            .try_reserve_exact(data.graphs.len())
            .map_err(|_| ImportError::Capacity)?;
        for graph in &data.graphs {
            let session = Session::restore(&graph.data, NODE_RESERVE, HISTORY_RESERVE)?;
            slots.push(Slot::new(graph.id, graph.name.clone(), session));
        }
        Ok(Self {
            key,
            id: data.id,
            name,
            // Content without a file behind it has not been written anywhere.
            unwritten: binding.is_none(),
            binding,
            slots,
            structure: 0,
            saved_structure: 0,
            next_token: 0,
            next_graph: data.next_graph,
            history: Vec::new(),
            cursor: 0,
            sample: false,
        })
    }

    pub const fn key(&self) -> u64 {
        self.key
    }

    pub const fn id(&self) -> DocumentId {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub const fn binding(&self) -> Option<&Binding> {
        self.binding.as_ref()
    }

    pub fn is_dirty(&self) -> bool {
        self.unwritten
            || self.structure != self.saved_structure
            || self
                .slots
                .iter()
                .any(|slot| slot.session.content() != slot.saved)
    }

    pub fn version(&self) -> Version {
        let mut version = Version::default();
        self.record(&mut version);
        version
    }

    /// Copy the current identity into `version`, reusing its storage.
    pub fn record(&self, version: &mut Version) {
        version.structure = self.structure;
        version.graphs.clear();
        let tokens = self
            .slots
            .iter()
            .map(|slot| (slot.id, slot.session.content()));
        version.graphs.extend(tokens);
    }

    /// Whether the document still holds exactly `version`. Allocates nothing.
    pub fn is_at(&self, version: &Version) -> bool {
        version.structure == self.structure
            && version.graphs.len() == self.slots.len()
            && self
                .slots
                .iter()
                .zip(&version.graphs)
                .all(|(slot, (id, token))| slot.id == *id && slot.session.content() == *token)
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
            graphs,
        })
    }

    /// Recovered content stays dirty until it is published.
    pub fn mark_unwritten(&mut self) {
        self.unwritten = true;
    }

    /// Record a completed publication of the snapshot identified by `version`.
    /// Edits made after that snapshot keep the document dirty.
    pub fn written(&mut self, version: &Version, binding: Binding) {
        for (id, token) in &version.graphs {
            if let Some(slot) = self.slots.iter_mut().find(|slot| slot.id == *id) {
                slot.saved = *token;
            }
        }
        self.saved_structure = version.structure;
        if let Some(name) = binding.path.file_stem() {
            self.name = name.to_string_lossy().into_owned();
        }
        self.binding = Some(binding);
        self.unwritten = false;
        self.sample = false;
    }

    pub fn path(&self) -> Option<&Path> {
        self.binding.as_ref().map(|binding| binding.path.as_path())
    }

    pub fn graphs(&self) -> impl Iterator<Item = (GraphTab, &str)> {
        self.slots.iter().map(|slot| {
            let tab = GraphTab {
                document: self.key,
                graph: slot.id,
            };
            (tab, &*slot.name)
        })
    }

    pub(super) fn first_tab(&self) -> Option<GraphTab> {
        self.graphs().next().map(|(tab, _)| tab)
    }

    fn slot(&self, graph: GraphId) -> Option<&Slot> {
        self.slots.iter().find(|slot| slot.id == graph)
    }

    /// Whether a graph holds no nodes and no frames.
    pub(in crate::studio) fn graph_is_empty(&self, tab: GraphTab) -> bool {
        self.session(tab.graph).is_some_and(|session| {
            session.graph().nodes().next().is_none() && session.graph().frames().next().is_none()
        })
    }

    pub(super) fn session(&self, graph: GraphId) -> Option<&Session> {
        self.slot(graph).map(|slot| &slot.session)
    }

    pub(super) fn session_mut(&mut self, graph: GraphId) -> Option<&mut Session> {
        self.slots
            .iter_mut()
            .find(|slot| slot.id == graph)
            .map(|slot| &mut slot.session)
    }

    pub(super) fn graph_name(&self, graph: GraphId) -> Option<&str> {
        self.slot(graph).map(|slot| &*slot.name)
    }

    pub(super) fn revision(&self, graph: GraphId) -> u64 {
        self.slot(graph).map_or(0, |slot| {
            slot.session
                .revision()
                .number()
                .saturating_sub(slot.baseline.number())
        })
    }

    pub(super) fn is_pristine_sample(&self, graph: GraphId) -> bool {
        self.sample
            && self.structure == 0
            && graph == GraphId::default()
            && self
                .slot(graph)
                .is_some_and(|slot| slot.session.revision() == slot.baseline)
    }
}
