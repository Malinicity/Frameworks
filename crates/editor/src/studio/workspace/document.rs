//! One open document: persistent identity, its graph sessions and its file binding.

use super::{GraphTab, HISTORY_RESERVE, NODE_RESERVE};
use crate::storage::{self, Base};
use std::path::{Path, PathBuf};
use visual::document::{DocumentData, DocumentId, GraphId, NamedGraph};
use visual::graph::{GraphError, ImportError, Revision, Session};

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

pub struct Document {
    key: u64,
    id: DocumentId,
    name: String,
    binding: Option<Binding>,
    slots: Vec<Slot>,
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
        let slots = graphs
            .into_iter()
            .zip(0..)
            .map(|((name, session), index)| Slot {
                id: GraphId::new(index),
                name,
                saved: session.content(),
                baseline: session.revision(),
                session,
            })
            .collect();
        Self {
            key,
            id: storage::new_identity(),
            name,
            binding: None,
            slots,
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
            slots.push(Slot {
                id: graph.id,
                name: graph.name.clone(),
                saved: session.content(),
                baseline: session.revision(),
                session,
            });
        }
        Ok(Self {
            key,
            id: data.id,
            name,
            // Content without a file behind it has not been written anywhere.
            unwritten: binding.is_none(),
            binding,
            slots,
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
            || self
                .slots
                .iter()
                .any(|slot| slot.session.content() != slot.saved)
    }

    /// Order-sensitive summary of the current content tokens.
    pub fn stamp(&self) -> u64 {
        self.slots.iter().fold(0_u64, |stamp, slot| {
            stamp.rotate_left(17) ^ slot.session.content()
        })
    }

    pub fn tokens(&self) -> Vec<u64> {
        self.slots
            .iter()
            .map(|slot| slot.session.content())
            .collect()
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
            graphs,
        })
    }

    /// Recovered content stays dirty until it is published.
    pub fn mark_unwritten(&mut self) {
        self.unwritten = true;
    }

    /// Record a completed publication of the snapshot identified by `tokens`.
    /// Edits made after that snapshot keep the document dirty.
    pub fn written(&mut self, tokens: &[u64], binding: Binding) {
        for (slot, token) in self.slots.iter_mut().zip(tokens) {
            slot.saved = *token;
        }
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
            && graph == GraphId::default()
            && self
                .slot(graph)
                .is_some_and(|slot| slot.session.revision() == slot.baseline)
    }
}
