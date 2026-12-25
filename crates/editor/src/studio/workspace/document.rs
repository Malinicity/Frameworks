//! One open document: the authored content and its binding to a file.
//!
//! Graphs, declarations and their history belong to [`Authoring`]. This type
//! adds what only an editor knows: where the document is saved and what of it
//! has been published.

use super::GraphTab;
use super::ancestry::Ancestry;
use crate::storage::{self, Base};
use std::path::{Path, PathBuf};
use visual::authoring::{
    Authoring, Copied, Editing, Outcome, Plan, Refactor, StructureError, Version,
};
use visual::document::{DocumentData, DocumentId, GraphId};
use visual::graph::{GraphError, ImportError, Kind, NodeId, Position, Revision, Session};

/// A publication that named its content at `binding` but could not be read
/// back. It settles nothing until the file is seen to hold those bytes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Unverified {
    pub version: Version,
    pub binding: Binding,
    /// Which publication of its document this is. The same bytes can be
    /// published to the same file twice; a read-back answers for one of them.
    ticket: u64,
}

impl Unverified {
    pub const fn ticket(&self) -> u64 {
        self.ticket
    }
}

/// The file a document is saved to and the content last seen there.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Binding {
    pub path: PathBuf,
    pub base: Base,
}

pub struct Document {
    key: u64,
    name: String,
    binding: Option<Binding>,
    authoring: Authoring,
    /// The content as the last confirmed publication wrote it.
    saved: Version,
    unverified: Option<Unverified>,
    /// Publications of this document that could not be read back so far.
    held: u64,
    /// The revision each graph had when it first appeared in this document.
    baselines: Vec<(GraphId, Revision)>,
    /// Content that exists only in memory or in a recovery draft.
    unwritten: bool,
    ancestry: Ancestry,
}

impl Document {
    pub(super) fn assemble(
        key: u64,
        name: String,
        graphs: impl IntoIterator<Item = (Box<str>, Session)>,
    ) -> Result<Self, GraphError> {
        let authoring = Authoring::new(storage::new_identity(), graphs);
        let authoring = authoring.map_err(|error| match error {
            StructureError::Graph(error) => error,
            _ => GraphError::Capacity,
        })?;
        Ok(Self::around(key, name, None, authoring))
    }

    fn around(key: u64, name: String, binding: Option<Binding>, authoring: Authoring) -> Self {
        let mut document = Self {
            key,
            name,
            binding,
            saved: authoring.version(),
            authoring,
            unverified: None,
            held: 0,
            baselines: Vec::new(),
            unwritten: false,
            ancestry: Ancestry::default(),
        };
        document.note_graphs();
        document
    }

    pub(super) fn untitled(key: u64, number: u32) -> Result<Self, GraphError> {
        let mut name = String::from("Untitled ");
        name.push_str(&number.to_string());
        let session = Session::new(
            visual::authoring::NODE_RESERVE,
            visual::authoring::HISTORY_RESERVE,
        )?;
        Self::assemble(key, name, [("Event Graph".into(), session)])
    }

    /// The demonstration, as a document that was never changed.
    pub(super) fn sample(key: u64) -> Result<Self, GraphError> {
        let mut made = Self::untitled(key, 0)?;
        super::sample::fill(&mut made.authoring)?;
        let data = made.authoring.snapshot()?;
        let authoring = Authoring::restore(&data).map_err(|_| GraphError::Capacity)?;
        let name = String::from("PlayerHealth");
        Ok(Self::around(key, name, None, authoring))
    }

    pub(super) fn restore(
        key: u64,
        data: &DocumentData,
        name: String,
        binding: Option<Binding>,
    ) -> Result<Self, ImportError> {
        // Content without a file behind it has not been written anywhere.
        let unwritten = binding.is_none();
        let mut document = Self::around(key, name, binding, Authoring::restore(data)?);
        document.unwritten = unwritten;
        if !unwritten {
            document.ancestry = Ancestry::opened(data);
        }
        Ok(document)
    }

    /// For content that did not come from its file, such as a recovered draft:
    /// `file` is what the file holds, or nothing if that is not known.
    pub fn descends_from(&mut self, file: Option<&DocumentData>) {
        self.ancestry = file.map_or_else(Ancestry::default, Ancestry::opened);
    }

    pub const fn key(&self) -> u64 {
        self.key
    }

    pub const fn id(&self) -> DocumentId {
        self.authoring.id()
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub const fn binding(&self) -> Option<&Binding> {
        self.binding.as_ref()
    }

    /// Declarations, references and diagnostics are read from here.
    pub const fn authoring(&self) -> &Authoring {
        &self.authoring
    }

    pub fn is_dirty(&self) -> bool {
        self.unwritten || self.unverified.is_some() || !self.authoring.is_at(&self.saved)
    }

    pub const fn unverified(&self) -> Option<&Unverified> {
        self.unverified.as_ref()
    }

    pub fn hold_unverified(&mut self, version: Version, binding: Binding) {
        self.held = self.held.wrapping_add(1);
        self.unverified = Some(Unverified {
            version,
            binding,
            ticket: self.held,
        });
    }

    pub fn version(&self) -> Version {
        self.authoring.version()
    }

    /// Copy the current identity into `version`, reusing its storage.
    pub fn record(&self, version: &mut Version) {
        self.authoring.record(version);
    }

    /// Whether the document still holds exactly `version`. Allocates nothing.
    pub fn is_at(&self, version: &Version) -> bool {
        self.authoring.is_at(version)
    }

    pub fn snapshot(&self) -> Result<DocumentData, GraphError> {
        self.authoring.snapshot()
    }

    /// Recovered content stays dirty until it is published.
    pub fn mark_unwritten(&mut self) {
        self.unwritten = true;
    }

    /// Record a completed publication of the snapshot identified by `version`.
    /// Edits made after that snapshot keep the document dirty.
    pub fn written(&mut self, version: &Version, binding: Binding) {
        self.saved.clone_from(version);
        self.unverified = None;
        if let Some(name) = binding.path.file_stem() {
            self.name = name.to_string_lossy().into_owned();
        }
        self.binding = Some(binding);
        self.unwritten = false;
        self.ancestry.published(&self.authoring, version);
    }

    /// What this document and its file last had in common.
    pub fn ancestor(&self) -> Option<&DocumentData> {
        self.ancestry.content(&self.authoring)
    }

    pub fn has_unsaved_merge(&self) -> bool {
        self.ancestry.base(&self.authoring).is_some()
    }

    /// The file content a save may replace without asking.
    pub fn expected_base(&self) -> Option<Base> {
        match self.ancestry.base(&self.authoring) {
            Some(base) => Some(base),
            None => Some(self.binding.as_ref()?.base),
        }
    }

    /// Record that the changes of `base` were merged into what was `before`.
    pub fn took_in(&mut self, base: Base) {
        if let Some(change) = self.authoring.newest_change() {
            self.ancestry.merged(change, base);
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.binding.as_ref().map(|binding| binding.path.as_path())
    }

    pub fn graphs(&self) -> impl Iterator<Item = (GraphTab, &str)> {
        self.authoring.graphs().map(|(graph, name)| {
            let tab = GraphTab {
                document: self.key,
                graph,
            };
            (tab, name)
        })
    }

    pub(super) fn first_tab(&self) -> Option<GraphTab> {
        self.graphs().next().map(|(tab, _)| tab)
    }

    /// Whether a graph holds no nodes and no frames.
    pub(in crate::studio) fn graph_is_empty(&self, tab: GraphTab) -> bool {
        self.session(tab.graph).is_some_and(|session| {
            session.graph().nodes().next().is_none() && session.graph().frames().next().is_none()
        })
    }

    pub(super) fn session(&self, graph: GraphId) -> Option<&Session> {
        self.authoring.session(graph)
    }

    pub(super) fn graph_name(&self, graph: GraphId) -> Option<&str> {
        self.authoring.name(graph)
    }

    fn baseline(&self, graph: GraphId) -> Option<Revision> {
        let found = self.baselines.iter().find(|(id, _)| *id == graph);
        found.map(|(_, revision)| *revision)
    }

    fn note_graphs(&mut self) {
        for (graph, _) in self.authoring.graphs() {
            if self.baselines.iter().any(|(id, _)| *id == graph) {
                continue;
            }
            if let Some(session) = self.authoring.session(graph) {
                self.baselines.push((graph, session.revision()));
            }
        }
    }

    pub(super) fn revision(&self, graph: GraphId) -> u64 {
        match (self.session(graph), self.baseline(graph)) {
            (Some(session), Some(baseline)) => session
                .revision()
                .number()
                .saturating_sub(baseline.number()),
            _ => 0,
        }
    }

    pub fn can_undo(&self) -> bool {
        self.authoring.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.authoring.can_redo()
    }

    pub(super) fn edit(&mut self, graph: GraphId) -> Editing<'_> {
        self.authoring.edit(graph)
    }

    pub(super) fn place(
        &mut self,
        graph: GraphId,
        kind: Kind,
        position: Position,
    ) -> Result<Option<NodeId>, GraphError> {
        self.authoring.place(graph, kind, position)
    }

    pub(super) fn paste(
        &mut self,
        graph: GraphId,
        copied: &Copied,
        position: Position,
    ) -> Result<Vec<NodeId>, StructureError> {
        self.authoring.paste_copied(graph, copied, position)
    }

    pub(in crate::studio) fn plan(&self, refactor: &Refactor) -> Result<Plan, StructureError> {
        self.authoring.plan(refactor)
    }

    pub(super) fn commit(&mut self, plan: Plan) -> Result<Outcome, StructureError> {
        let outcome = self.authoring.commit(plan)?;
        self.note_graphs();
        Ok(outcome)
    }

    pub(in crate::studio) fn free_name(&self, base: &str) -> String {
        self.authoring.free_name(base)
    }

    pub(super) fn create_graph(&mut self, name: &str) -> Result<GraphId, StructureError> {
        let graph = self.authoring.create_graph(name)?;
        self.note_graphs();
        Ok(graph)
    }

    pub(super) fn duplicate_graph(&mut self, source: GraphId) -> Result<GraphId, StructureError> {
        let graph = self.authoring.duplicate_graph(source)?;
        self.note_graphs();
        Ok(graph)
    }

    pub(super) fn rename_graph(
        &mut self,
        graph: GraphId,
        name: &str,
    ) -> Result<(), StructureError> {
        self.authoring.rename_graph(graph, name)
    }

    pub(super) fn delete_graph(&mut self, graph: GraphId) -> Result<(), StructureError> {
        self.authoring.delete_graph(graph)
    }

    pub(super) fn undo(&mut self) -> Result<Option<GraphId>, GraphError> {
        self.authoring.undo()
    }

    pub(super) fn redo(&mut self) -> Result<Option<GraphId>, GraphError> {
        self.authoring.redo()
    }
}
