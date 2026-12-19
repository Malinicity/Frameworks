//! What is different between the open document and a file, without merging
//! anything: what the program means first, and apart from it what only moved.

use super::merge::words::{describe, holds};
use super::{Action, Purpose};
use crate::storage::{self, Disk, Loaded, StoreError};
use crate::studio::build::Target;
use crate::studio::navigate::{Hit, Place};
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::PathBuf;
use visual::document::{Difference, DocumentData, Edited, GraphId, Subject, differences};
use visual::graph::{GraphError, NodeRecord};

fn record(data: &DocumentData, graph: GraphId, node: usize) -> Option<&NodeRecord> {
    let graph = data.graphs.iter().find(|held| held.id == graph)?;
    graph.data.nodes.iter().find(|held| held.id == node)
}

const fn node(subject: Subject) -> Option<(GraphId, usize)> {
    match subject {
        Subject::Node(graph, node)
        | Subject::Layout(graph, node)
        | Subject::Input(graph, node, _)
        | Subject::Output(graph, node, _) => Some((graph, node)),
        _ => None,
    }
}

/// The parts of a node that are different.
fn parts(before: &NodeRecord, after: &NodeRecord) -> Vec<&'static str> {
    let [old, new] = [&before.properties, &after.properties];
    let parts = [
        (before.kind != after.kind, "what it does"),
        (before.title != after.title, "title"),
        (before.literal != after.literal, "value"),
        (old.enabled != new.enabled, "enabled"),
        (old.breakpoint != new.breakpoint, "breakpoint"),
        (old.target != new.target, "target"),
    ];
    let parts = parts.into_iter().filter(|(differs, _)| *differs);
    parts.map(|(_, name)| name).collect()
}

/// The rows of one comparison: the file was `before`, the document is now
/// `after`.
fn rows(before: &DocumentData, after: &DocumentData) -> Vec<Hit> {
    let found = differences(before, after);
    // Where an added or a deleted node stands is not a change of its own.
    let is_new = |graph, node| {
        let mut all = found.iter();
        let there = Subject::Node(graph, node);
        all.any(|held| held.subject == there && held.edited != Edited::Changed)
    };
    let seen = |held: &&Difference| match held.subject {
        Subject::Layout(graph, node) => !is_new(graph, node),
        _ => true,
    };
    let is_looks =
        |held: &&Difference| matches!(held.subject, Subject::Layout(..) | Subject::Frame(..));
    let (looks, means): (Vec<&Difference>, Vec<&Difference>) =
        found.iter().filter(seen).partition(is_looks);
    let mut hits = Vec::new();
    for (title, group) in [
        ("Changes of the program", means),
        ("Only moved, or comments", looks),
    ] {
        let count = group.len().to_string();
        hits.push(Hit {
            label: [title, "  —  ", &count].concat(),
            place: None,
        });
        hits.extend(group.into_iter().map(|held| row([after, before], *held)));
    }
    hits
}

fn row(sides: [&DocumentData; 2], held: Difference) -> Hit {
    let [after, _] = sides;
    let mut label = ["        ", held.edited.label(), " · "].concat();
    label.push_str(&describe(sides, held.subject));
    if let Some((graph, id)) = node(held.subject) {
        let [new, old] = sides.map(|side| record(side, graph, id));
        if let Some(record) = new.or(old) {
            label.push_str("  ·  ");
            label.push_str(match &record.title {
                Some(title) => title,
                None => record.kind.title(),
            });
        }
        if let (Subject::Node(..), Some(old), Some(new)) = (held.subject, old, new) {
            label.push_str("  ·  ");
            label.push_str(&parts(old, new).join(", "));
        }
    }
    let document = after.id.number();
    let there = held.edited != Edited::Removed && holds(after, held.subject);
    let target = match (held.subject, held.subject.graph()) {
        (Subject::Declaration(symbol), _) => Some(Target::Declaration { document, symbol }),
        (_, Some(graph)) => Some(Target::Graph {
            document,
            graph,
            at: node(held.subject)
                .and_then(|(graph, id)| record(after, graph, id))
                .map(|record| record.position),
        }),
        (_, None) => None,
    };
    Hit {
        label,
        place: target.filter(|_| there).map(Place::Far),
    }
}

impl Studio {
    /// Compare the document in front with the file it was saved to.
    pub(super) fn compare_saved(&mut self) -> Task<Message> {
        let document = self.workspace.document();
        let Some(path) = document.and_then(|held| held.path()).map(PathBuf::from) else {
            self.status = "This document has never been saved";
            return Task::none();
        };
        self.compare(self.workspace.active.document(), path)
    }

    pub(super) fn compare_with(&mut self) -> Task<Message> {
        let key = self.workspace.active.document();
        self.browse(Purpose::Compare { key })
    }

    pub(super) fn compare(&mut self, key: u64, path: PathBuf) -> Task<Message> {
        let Some(operation) = self.files.next_operation() else {
            self.status = GraphError::Exhausted.message();
            return Task::none();
        };
        self.files.comparing = Some((operation, key));
        self.status = "Reading the file…";
        let lost = Action::Compared(operation, Err(StoreError::Interrupted));
        self.background(lost, move || {
            Action::Compared(operation, storage::load(&Disk, &path))
        })
    }

    pub(super) fn finish_comparison(
        &mut self,
        operation: u64,
        read: Result<Loaded, StoreError>,
    ) -> Task<Message> {
        let wanted = self.files.comparing.take_if(|held| held.0 == operation);
        let held = wanted.and_then(|(_, key)| self.workspace.get(key));
        let Some(document) = held else {
            return Task::none();
        };
        let loaded = match read {
            Ok(loaded) => loaded,
            Err(error) => {
                self.status = error.message();
                return Task::none();
            }
        };
        if loaded.document.id != document.id() {
            self.status = "That file holds a different document, not another version of this one";
            return Task::none();
        }
        let now = match document.snapshot() {
            Ok(now) => now,
            Err(error) => {
                self.status = error.message();
                return Task::none();
            }
        };
        let place = storage::display(&loaded.path);
        let title = [document.name(), ", compared with ", &place].concat();
        self.status = "Compared · nothing was changed";
        let shown = self.show_rows(title, rows(&loaded.document, &now));
        Task::batch([self.reset_dock_scroll(), shown])
    }
}
