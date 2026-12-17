//! Merging changes that another program wrote to the file of an open
//! document. The file is read and admitted like any opened document, what it
//! would change is shown first, and the result is one step of history that is
//! saved only when the user saves.

use super::{Action, Dialog};
use crate::storage::{self, Base, Disk, Loaded, StoreError};
use crate::studio::declare::Act;
use crate::studio::workspace::Version;
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::PathBuf;
use std::sync::Arc;
use visual::authoring::{Refactor, StructureError};
use visual::document::{DocumentData, GraphId, Proposal, Side, Subject};
use visual::graph::{GraphError, SymbolId};

#[derive(Clone, Debug)]
pub struct Request {
    operation: u64,
    key: u64,
    version: Version,
    path: PathBuf,
    result: Result<Loaded, StoreError>,
}

/// One subject both sides changed, and the side the user has chosen for it.
#[derive(Clone, Debug)]
pub struct Clash {
    pub subject: String,
    pub reason: &'static str,
    pub side: Side,
}

/// A merge waiting for the user's decision.
#[derive(Clone, Debug)]
pub struct Review {
    key: u64,
    version: Version,
    base: Base,
    proposal: Arc<Proposal>,
    path: PathBuf,
    /// What the file would add, remove or change without any conflict.
    pub incoming: Vec<String>,
    pub clashes: Vec<Clash>,
    /// Where each conflict and then each incoming change is in this document,
    /// or nothing for what only the file has.
    places: Vec<Option<Subject>>,
}

impl Review {
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// What row `index` shows in this document: conflicts first, then
    /// incoming changes.
    pub fn place(&self, index: usize) -> Option<Subject> {
        self.places.get(index).copied().flatten()
    }
}

fn graph_name(data: &DocumentData, id: GraphId) -> Option<&str> {
    let graph = data.graphs.iter().find(|graph| graph.id == id)?;
    Some(&graph.name)
}

fn declared_name(data: &DocumentData, id: SymbolId) -> Option<&str> {
    let symbols = &data.symbols;
    if let Some(item) = symbols.function(id) {
        return graph_name(data, item.graph);
    }
    if let Some(item) = symbols.expansion(id) {
        return graph_name(data, item.graph);
    }
    let name = if let Some(item) = symbols.variable(id) {
        &item.name
    } else if let Some(item) = symbols.structure(id) {
        &item.name
    } else if let Some(item) = symbols.enumeration(id) {
        &item.name
    } else if let Some(item) = symbols.signal(id) {
        &item.name
    } else if let Some(item) = symbols.class(id) {
        &item.name
    } else {
        &symbols.import(id)?.name
    };
    Some(name)
}

/// Whether `subject` can be shown in `data`.
fn holds(data: &DocumentData, subject: Subject) -> bool {
    let graph = |id| data.graphs.iter().find(|graph| graph.id == id);
    match subject {
        Subject::Declaration(id) => declared_name(data, id).is_some(),
        Subject::Graph(id) | Subject::Frame(id, _) => graph(id).is_some(),
        Subject::Node(id, node) | Subject::Layout(id, node) | Subject::Input(id, node, _) => {
            let nodes = graph(id).map(|graph| graph.data.nodes.iter());
            nodes.is_some_and(|mut nodes| nodes.any(|held| held.id == node))
        }
    }
}

/// `subject` in words, named from whichever side still has it.
fn describe(sides: [&DocumentData; 2], subject: Subject) -> String {
    let [first, second] = sides;
    let graph = |id| match graph_name(first, id) {
        Some(name) => Some(name),
        None => graph_name(second, id),
    };
    let mut text = String::new();
    let part = match subject {
        Subject::Declaration(id) => {
            text.push_str("Declaration ");
            let name = match declared_name(first, id) {
                Some(name) => Some(name),
                None => declared_name(second, id),
            };
            text.extend(name);
            return text;
        }
        Subject::Graph(id) => {
            text.push_str("Graph ");
            text.extend(graph(id));
            return text;
        }
        Subject::Node(id, node) => ("Node ", id, node),
        Subject::Layout(id, node) => ("Position of node ", id, node),
        Subject::Input(id, node, _) => ("Connection into node ", id, node),
        Subject::Frame(id, frame) => ("Frame ", id, frame),
    };
    let (what, id, index) = part;
    text.push_str(what);
    text.push_str(&index.saturating_add(1).to_string());
    text.push_str(" in ");
    text.extend(graph(id));
    text
}

impl Studio {
    pub(super) fn request_merge(&mut self) -> Task<Message> {
        let key = self.workspace.active.document();
        if self.files.is_saving(key) {
            self.status = "Wait for the save to finish before merging";
            return Task::none();
        }
        let Some(document) = self.workspace.get(key) else {
            return Task::none();
        };
        let Some(path) = document.path().map(PathBuf::from) else {
            self.status = "This document has never been saved, so no other program has changed it";
            return Task::none();
        };
        let version = document.version();
        let Some(operation) = self.files.next_operation() else {
            self.status = GraphError::Exhausted.message();
            return Task::none();
        };
        self.files.merging = Some(operation);
        self.status = "Reading the file…";
        let mut request = Request {
            operation,
            key,
            version,
            path,
            result: Err(StoreError::Interrupted),
        };
        self.background(Action::MergeRead(request.clone()), move || {
            request.result = storage::load(&Disk, &request.path);
            Action::MergeRead(request)
        })
    }

    pub(super) fn finish_merge_read(&mut self, request: Request) -> Task<Message> {
        if self.files.merging != Some(request.operation) {
            return Task::none();
        }
        self.files.merging = None;
        let Some(document) = self.workspace.get(request.key) else {
            return Task::none();
        };
        if self.files.dialog.is_some()
            || self.files.is_saving(request.key)
            || !document.is_at(&request.version)
        {
            self.status = "The document changed, so nothing was merged";
            return Task::none();
        }
        let loaded = match request.result {
            Ok(loaded) => loaded,
            Err(error) => return self.refuse_merge(error.message(), &request.path),
        };
        if loaded.document.id != document.id() {
            return self.refuse_merge(
                "That file now holds a different document. Open it instead.",
                &request.path,
            );
        }
        if document.expected_base() == Some(loaded.base) {
            self.status = "No other program has changed the file";
            return Task::none();
        }
        if document.has_unsaved_merge() {
            return self.refuse_merge(
                "Save the merged changes before merging the file again",
                &request.path,
            );
        }
        let Some(ancestor) = document.ancestor() else {
            return self.refuse_merge(
                "The version this document and the file started from is not known. Save a copy, or revert to the file.",
                &request.path,
            );
        };
        let local = match document.snapshot() {
            Ok(data) => data,
            Err(error) => return self.refuse_merge(error.message(), &request.path),
        };
        let proposal = match Proposal::new(ancestor, &local, &loaded.document) {
            Ok(proposal) => proposal,
            Err(error) => return self.refuse_merge(error.message(), &request.path),
        };
        let sides = [proposal.external(), &local];
        let conflicts = proposal.conflicts().iter().map(|found| found.subject);
        let changes = proposal.incoming().iter().map(|found| found.subject);
        let places = conflicts
            .chain(changes)
            .map(|subject| holds(&local, subject).then_some(subject))
            .collect();
        let incoming = proposal
            .incoming()
            .iter()
            .map(|difference| {
                let mut line = String::from(difference.edited.label());
                line.push_str(" · ");
                line.push_str(&describe(sides, difference.subject));
                line
            })
            .collect();
        let clashes = proposal
            .conflicts()
            .iter()
            .map(|conflict| Clash {
                subject: describe(sides, conflict.subject),
                reason: conflict.reason.message(),
                side: Side::Local,
            })
            .collect();
        self.status = "Review the changes from the file";
        self.files.dialog = Some(Dialog::Merge(Review {
            key: request.key,
            version: request.version,
            base: loaded.base,
            proposal: Arc::new(proposal),
            path: request.path,
            incoming,
            clashes,
            places,
        }));
        Task::none()
    }

    /// Switch which side one conflict of the open review takes.
    pub(super) fn choose_merge_side(&mut self, index: usize) -> Task<Message> {
        if let Some(Dialog::Merge(review)) = &mut self.files.dialog
            && let Some(clash) = review.clashes.get_mut(index)
        {
            clash.side = match clash.side {
                Side::Local => Side::External,
                Side::External => Side::Local,
            };
        }
        Task::none()
    }

    /// Close the review and show what one of its rows is about. Nothing is
    /// merged; the review is opened again from the File menu.
    pub(super) fn show_merge_subject(&mut self, index: usize) -> Task<Message> {
        let Some(Dialog::Merge(review)) = &self.files.dialog else {
            return Task::none();
        };
        let Some(subject) = review.place(index) else {
            return Task::none();
        };
        self.files.dialog = None;
        let shown = match subject {
            Subject::Declaration(id) => self.declare(Act::Select(id)),
            Subject::Graph(graph) | Subject::Frame(graph, _) => {
                self.declare(Act::Goto(graph, None))
            }
            Subject::Node(graph, index)
            | Subject::Layout(graph, index)
            | Subject::Input(graph, index, _) => {
                let node = self.workspace.document().and_then(|document| {
                    let session = document.authoring().session(graph)?;
                    let mut nodes = session.graph().nodes();
                    nodes
                        .find(|node| node.id().number() == index)
                        .map(|n| n.id())
                });
                self.declare(Act::Goto(graph, node))
            }
        };
        self.status = "Nothing was merged · choose Merge External Changes… again when ready";
        shown
    }

    pub(super) fn confirm_merge(&mut self, review: Review) -> Task<Message> {
        let Some(document) = self.workspace.get(review.key) else {
            return Task::none();
        };
        if !document.is_at(&review.version) || self.files.is_saving(review.key) {
            self.status = "The document changed, so nothing was merged";
            return Task::none();
        }
        let sides: Vec<Side> = review.clashes.iter().map(|clash| clash.side).collect();
        let merged = match review.proposal.resolve(&sides) {
            Ok(data) => data,
            Err(error) => return self.refuse_merge(error.message(), &review.path),
        };
        match document.plan(&Refactor::Adopt(Box::new(merged))) {
            Ok(plan) => {
                if let Err(error) = self.workspace.commit(review.key, plan) {
                    return self.refuse_merge(error.message(), &review.path);
                }
            }
            Err(StructureError::Graph(GraphError::NoChange)) => {
                self.status = "Every decision kept this document as it is · nothing to merge";
                return Task::none();
            }
            Err(error) => return self.refuse_merge(error.message(), &review.path),
        }
        if let Some(document) = self.workspace.get_mut(review.key) {
            document.took_in(review.base);
        }
        self.shown("Changes merged · Ctrl+Z undoes the merge, Ctrl+S saves it")
    }

    fn refuse_merge(&mut self, message: &'static str, path: &std::path::Path) -> Task<Message> {
        self.status = message;
        self.files.dialog = Some(Dialog::Notice {
            title: "Nothing was merged",
            message,
            path: storage::display(path),
        });
        Task::none()
    }
}
