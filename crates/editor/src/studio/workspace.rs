//! Open documents and the graph tabs that look into them.

mod ancestry;
mod declare;
mod document;
mod sample;
#[cfg(test)]
mod tests;

pub use document::{Binding, Document};
pub use visual::authoring::{Editing, StructureError, Version};

use visual::document::GraphId;
use visual::graph::{GraphError, Revision, Session};

use visual::authoring::HISTORY_RESERVE;
pub(super) use visual::authoring::NODE_RESERVE;
/// Documents that can be open at once.
pub(super) const MAX_DOCUMENTS: usize = 32;

/// One graph of one open document. The document part is a per-open key, so a
/// message addressed to a closed document can never reach a newer one.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GraphTab {
    document: u64,
    graph: GraphId,
}

impl GraphTab {
    pub const fn document(self) -> u64 {
        self.document
    }

    pub const fn graph(self) -> GraphId {
        self.graph
    }

    /// Another graph of the same open document.
    pub const fn with_graph(self, graph: GraphId) -> Self {
        Self { graph, ..self }
    }
}

pub struct Workspace {
    /// Never empty, and every entry owns at least one graph.
    documents: Vec<Document>,
    tabs: Vec<GraphTab>,
    pub active: GraphTab,
    /// Shown if the invariant above were ever broken; never edited.
    fallback: Session,
    next_key: u64,
    untitled: u32,
}

impl Workspace {
    pub fn new() -> Result<Self, GraphError> {
        let mut workspace = Self {
            documents: Vec::new(),
            tabs: Vec::new(),
            active: GraphTab::default(),
            fallback: Session::new(0, 0)?,
            next_key: 0,
            untitled: 0,
        };
        let key = workspace.allocate()?;
        workspace.insert(sample::document(key)?);
        Ok(workspace)
    }

    fn allocate(&mut self) -> Result<u64, GraphError> {
        let key = self.next_key;
        self.next_key = key.checked_add(1).ok_or(GraphError::Exhausted)?;
        Ok(key)
    }

    pub(super) fn insert(&mut self, document: Document) {
        let tab = document.first_tab();
        self.documents.push(document);
        if let Some(tab) = tab {
            self.tabs.push(tab);
            self.active = tab;
        }
    }

    pub fn create(&mut self) -> Result<(), GraphError> {
        self.admit_document()?;
        self.untitled = self.untitled.saturating_add(1);
        let key = self.allocate()?;
        self.insert(Document::untitled(key, self.untitled)?);
        Ok(())
    }

    pub fn create_sample(&mut self) -> Result<(), GraphError> {
        self.admit_document()?;
        let key = self.allocate()?;
        self.insert(sample::document(key)?);
        Ok(())
    }

    /// Materialize parsed content as a new open document. Nothing changes on error.
    pub fn adopt(
        &mut self,
        data: &visual::document::DocumentData,
        name: String,
        binding: Option<Binding>,
    ) -> Result<u64, visual::graph::ImportError> {
        self.admit_document()?;
        let document = Document::restore(self.next_key, data, name, binding)?;
        let key = self.allocate().map_err(visual::graph::ImportError::Graph)?;
        self.insert(document);
        Ok(key)
    }

    /// Put freshly read content in the place of an open document, under a new
    /// key. Tabs of graphs that still exist stay. Nothing changes on error.
    pub fn replace(
        &mut self,
        key: u64,
        data: &visual::document::DocumentData,
        binding: Binding,
    ) -> Result<(), visual::graph::ImportError> {
        let index = self
            .documents
            .iter()
            .position(|document| document.key() == key)
            .ok_or(GraphError::StaleRevision)?;
        let name = match binding.path.file_stem() {
            Some(stem) => stem.to_string_lossy().into_owned(),
            None => String::new(),
        };
        let fresh = Document::restore(self.next_key, data, name, Some(binding))?;
        let new = self.allocate()?;
        for tab in &mut self.tabs {
            if tab.document == key {
                tab.document = new;
            }
        }
        if self.active.document == key {
            self.active.document = new;
        }
        let slot = self
            .documents
            .get_mut(index)
            .ok_or(GraphError::StaleRevision)?;
        *slot = fresh;
        self.settle_tabs(new);
        Ok(())
    }

    fn admit_document(&self) -> Result<(), GraphError> {
        if self.documents.len() < MAX_DOCUMENTS {
            Ok(())
        } else {
            Err(GraphError::Capacity)
        }
    }

    /// Remove a document and its tabs. Closing the last one leaves a new empty document.
    pub fn remove(&mut self, key: u64) -> Result<(), GraphError> {
        let index = self
            .documents
            .iter()
            .position(|document| document.key() == key)
            .ok_or(GraphError::StaleRevision)?;
        if self.documents.len() == 1 {
            self.create()?;
        }
        self.documents.remove(index);
        self.tabs.retain(|tab| tab.document != key);
        if self.tabs.is_empty()
            && let Some(tab) = self.documents.first().and_then(Document::first_tab)
        {
            self.tabs.push(tab);
        }
        if self.active.document == key
            && let Some(tab) = self.tabs.last()
        {
            self.active = *tab;
        }
        Ok(())
    }

    pub fn documents(&self) -> &[Document] {
        &self.documents
    }

    pub fn get(&self, key: u64) -> Option<&Document> {
        self.documents.iter().find(|document| document.key() == key)
    }

    pub fn get_mut(&mut self, key: u64) -> Option<&mut Document> {
        self.documents
            .iter_mut()
            .find(|document| document.key() == key)
    }

    pub fn document(&self) -> Option<&Document> {
        self.get(self.active.document)
    }

    pub fn session(&self) -> &Session {
        match self.document().and_then(|d| d.session(self.active.graph)) {
            Some(session) => session,
            None => &self.fallback,
        }
    }

    /// Begin one edit of the active graph.
    pub fn edit(&mut self) -> Result<Editing<'_>, GraphError> {
        let tab = self.active;
        let document = self.get_mut(tab.document);
        Ok(document.ok_or(GraphError::StaleRevision)?.edit(tab.graph))
    }

    /// Undo the newest step of the active document and show the graph it changed.
    /// Returns whether a different graph came forward.
    pub fn undo(&mut self, expected: Revision) -> Result<bool, GraphError> {
        self.travel(expected, Document::undo)
    }

    pub fn redo(&mut self, expected: Revision) -> Result<bool, GraphError> {
        self.travel(expected, Document::redo)
    }

    fn travel(
        &mut self,
        expected: Revision,
        step: fn(&mut Document) -> Result<Option<GraphId>, GraphError>,
    ) -> Result<bool, GraphError> {
        if self.session().revision() != expected {
            return Err(GraphError::StaleRevision);
        }
        let before = self.active;
        let document = self.get_mut(before.document);
        let touched = step(document.ok_or(GraphError::StaleRevision)?)?;
        self.settle_tabs(before.document);
        if let Some(graph) = touched {
            self.open(GraphTab {
                document: before.document,
                graph,
            });
        }
        Ok(self.active != before)
    }

    /// Drop tabs of graphs that left a document and keep it reachable.
    fn settle_tabs(&mut self, key: u64) {
        let Some(document) = self.documents.iter().find(|document| document.key() == key) else {
            return;
        };
        self.tabs
            .retain(|tab| tab.document != key || document.session(tab.graph).is_some());
        let shown = self.tabs.iter().copied().find(|tab| tab.document == key);
        let fallback = shown.or_else(|| document.first_tab());
        let Some(tab) = fallback else {
            return;
        };
        if !self.tabs.contains(&tab) {
            self.tabs.push(tab);
        }
        if self.active.document == key && document.session(self.active.graph).is_none() {
            self.active = tab;
        }
    }

    pub fn create_graph(&mut self, key: u64, name: &str) -> Result<(), StructureError> {
        let document = self.get_mut(key).ok_or(GraphError::StaleRevision)?;
        let graph = document.create_graph(name)?;
        self.open(GraphTab {
            document: key,
            graph,
        });
        Ok(())
    }

    pub fn duplicate_graph(&mut self, tab: GraphTab) -> Result<(), StructureError> {
        let document = self
            .get_mut(tab.document)
            .ok_or(GraphError::StaleRevision)?;
        let graph = document.duplicate_graph(tab.graph)?;
        self.open(GraphTab { graph, ..tab });
        Ok(())
    }

    pub fn rename_graph(&mut self, tab: GraphTab, name: &str) -> Result<(), StructureError> {
        let document = self
            .get_mut(tab.document)
            .ok_or(GraphError::StaleRevision)?;
        document.rename_graph(tab.graph, name)
    }

    pub fn delete_graph(&mut self, tab: GraphTab) -> Result<(), StructureError> {
        let document = self
            .get_mut(tab.document)
            .ok_or(GraphError::StaleRevision)?;
        document.delete_graph(tab.graph)?;
        self.settle_tabs(tab.document);
        Ok(())
    }

    pub fn can_undo(&self) -> bool {
        self.document().is_some_and(Document::can_undo)
    }

    pub fn can_redo(&self) -> bool {
        self.document().is_some_and(Document::can_redo)
    }

    pub fn label(&self, tab: GraphTab) -> &str {
        let Some(name) = self
            .get(tab.document)
            .and_then(|document| document.graph_name(tab.graph))
        else {
            return "";
        };
        name
    }

    /// What a build of the document in front depends on: the stamps of that
    /// document and of every document it imports, directly or not. Anything
    /// that can change the generated source changes it.
    pub fn build_stamp(&self) -> u64 {
        let Some(main) = self.document() else {
            return 0;
        };
        let mut closure: Vec<&Document> = Vec::new();
        let mut pending = vec![main];
        while let Some(current) = pending.pop() {
            if closure.iter().any(|held| held.key() == current.key()) {
                continue;
            }
            closure.push(current);
            for import in &current.authoring().symbols().imports {
                let found = self
                    .documents
                    .iter()
                    .find(|other| other.id() == import.document);
                pending.extend(found);
            }
        }
        closure.sort_by_key(|held| held.key());
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for held in closure {
            for part in [held.key(), held.authoring().stamp()] {
                hash = (hash ^ part).wrapping_mul(0x0100_0000_01b3);
            }
        }
        hash
    }

    pub fn revision(&self) -> u64 {
        self.document()
            .map_or(0, |document| document.revision(self.active.graph))
    }

    /// True while the active graph is the unmodified event graph of the sample.
    pub fn is_pristine_sample(&self) -> bool {
        self.document()
            .is_some_and(|document| document.is_pristine_sample(self.active.graph))
    }

    pub fn tabs(&self) -> &[GraphTab] {
        &self.tabs
    }

    pub fn open(&mut self, tab: GraphTab) {
        let exists = self
            .get(tab.document)
            .is_some_and(|document| document.session(tab.graph).is_some());
        if !exists {
            return;
        }
        if !self.tabs.contains(&tab) {
            self.tabs.push(tab);
        }
        self.active = tab;
    }

    /// Bring a document forward on its first open tab.
    pub fn activate(&mut self, key: u64) {
        if self.active.document == key {
            return;
        }
        let tab = self
            .tabs
            .iter()
            .copied()
            .find(|tab| tab.document == key)
            .or_else(|| self.get(key).and_then(Document::first_tab));
        if let Some(tab) = tab {
            self.open(tab);
        }
    }

    pub fn next_open(&self, reverse: bool) -> GraphTab {
        let count = self.tabs.len();
        let next = self
            .tabs
            .iter()
            .position(|tab| *tab == self.active)
            .and_then(|index| {
                let step = if reverse { count - 1 } else { 1 };
                self.tabs.get((index + step) % count)
            });
        match next {
            Some(tab) => *tab,
            None => self.active,
        }
    }

    /// Whether closing this tab would close its document.
    pub fn is_last_tab_of_document(&self, tab: GraphTab) -> bool {
        self.tabs.contains(&tab)
            && !self
                .tabs
                .iter()
                .any(|other| other.document == tab.document && *other != tab)
    }

    /// Hide a tab whose document stays open through another tab.
    pub fn close(&mut self, tab: GraphTab) {
        if self.is_last_tab_of_document(tab) {
            return;
        }
        let Some(index) = self.tabs.iter().position(|other| *other == tab) else {
            return;
        };
        self.tabs.remove(index);
        if self.active == tab
            && let Some(next) = self.tabs.get(index).or(self.tabs.last())
        {
            self.active = *next;
        }
    }

    pub fn tab(&self, key: u64, graph: u32) -> GraphTab {
        GraphTab {
            document: key,
            graph: GraphId::new(graph),
        }
    }
}
