//! Structural edits of a document, and the one history that orders them
//! together with the edits recorded inside each graph session.
//!
//! A graph edit stays a delta in its `Session`; the history only remembers
//! which graph recorded it. A deleted graph lives on in its history entry, so
//! deletion is reversible without copying or files.

use super::{Document, Slot};
use crate::studio::workspace::{HISTORY_RESERVE, NODE_RESERVE};
use visual::document::{GraphId, MAX_GRAPHS, valid_graph_name};
use visual::graph::{GraphError, Session};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StructureError {
    InvalidName,
    NameTaken,
    TooManyGraphs,
    LastGraph,
    Graph(GraphError),
}

impl StructureError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::InvalidName => "A graph name must contain 1–80 characters.",
            Self::NameTaken => "Another graph in this document already has that name.",
            Self::TooManyGraphs => "A document holds at most 64 graphs.",
            Self::LastGraph => "A document keeps at least one graph. Close the document instead.",
            Self::Graph(error) => error.message(),
        }
    }
}

impl From<GraphError> for StructureError {
    fn from(error: GraphError) -> Self {
        Self::Graph(error)
    }
}

pub(super) enum Change {
    /// The slot is held here while it is not part of the document.
    Presence {
        index: usize,
        absent: Option<Box<Slot>>,
    },
    /// Holds whichever of the two names is not in use.
    Name { graph: GraphId, other: Box<str> },
}

pub(super) enum Step {
    /// One edit recorded in the session of this graph.
    Graph(GraphId),
    Structure {
        change: Change,
        before: u64,
        after: u64,
    },
}

/// Names are compared without regard to case, so two tabs never read alike.
fn same_name(first: &str, second: &str) -> bool {
    first.to_lowercase() == second.to_lowercase()
}

impl Document {
    pub const fn can_undo(&self) -> bool {
        self.cursor > 0
    }

    pub fn can_redo(&self) -> bool {
        self.cursor < self.history.len()
    }

    /// Run one edit against a graph and remember it if it was recorded.
    pub(in crate::studio::workspace) fn edit<T>(
        &mut self,
        graph: GraphId,
        run: impl FnOnce(&mut Session) -> Result<T, GraphError>,
    ) -> Result<T, GraphError> {
        self.history
            .try_reserve(1)
            .map_err(|_| GraphError::Capacity)?;
        let session = self.session_mut(graph).ok_or(GraphError::StaleRevision)?;
        let before = session.content();
        let result = run(session);
        if session.content() != before {
            self.history.truncate(self.cursor);
            self.history.push(Step::Graph(graph));
            self.cursor += 1;
        }
        result
    }

    pub(in crate::studio) fn admit_name(
        &self,
        name: &str,
        renaming: Option<GraphId>,
    ) -> Result<(), StructureError> {
        if !valid_graph_name(name) {
            return Err(StructureError::InvalidName);
        }
        let taken = self
            .slots
            .iter()
            .any(|slot| Some(slot.id) != renaming && same_name(&slot.name, name));
        if taken {
            return Err(StructureError::NameTaken);
        }
        Ok(())
    }

    /// A free name for a new graph: `base`, then `base 2`, `base 3`, and so on.
    pub(in crate::studio) fn free_name(&self, base: &str) -> String {
        const SUFFIX: usize = 4;
        let mut name: String = base.chars().take(80 - SUFFIX).collect();
        name.truncate(name.trim_end().len());
        let stem = name.len();
        for number in 2..=MAX_GRAPHS + 2 {
            if self.admit_name(&name, None).is_ok() {
                break;
            }
            name.truncate(stem);
            name.push(' ');
            name.push_str(&number.to_string());
        }
        name
    }

    pub(in crate::studio::workspace) fn create_graph(
        &mut self,
        name: &str,
    ) -> Result<GraphId, StructureError> {
        self.admit_name(name, None)?;
        let session = Session::new(NODE_RESERVE, HISTORY_RESERVE)?;
        self.insert_graph(self.slots.len(), name.into(), session)
    }

    /// Copy a graph's content by value under a new identity, without history.
    pub(in crate::studio::workspace) fn duplicate_graph(
        &mut self,
        source: GraphId,
    ) -> Result<GraphId, StructureError> {
        let index = self.index(source)?;
        let slot = self.slots.get(index).ok_or(GraphError::StaleRevision)?;
        let data = slot.session.snapshot()?;
        let session = Session::restore(&data, NODE_RESERVE, HISTORY_RESERVE)
            .map_err(|_| GraphError::Capacity)?;
        let mut base: String = slot.name.chars().take(70).collect();
        base.truncate(base.trim_end().len());
        base.push_str(" copy");
        let name = self.free_name(&base);
        self.admit_name(&name, None)?;
        self.insert_graph(index + 1, name.into_boxed_str(), session)
    }

    fn insert_graph(
        &mut self,
        index: usize,
        name: Box<str>,
        session: Session,
    ) -> Result<GraphId, StructureError> {
        if self.slots.len() >= MAX_GRAPHS {
            return Err(StructureError::TooManyGraphs);
        }
        let next = self
            .next_graph
            .checked_add(1)
            .ok_or(GraphError::Exhausted)?;
        let after = self.prepare_step()?;
        self.slots
            .try_reserve(1)
            .map_err(|_| GraphError::Capacity)?;
        let id = GraphId::new(self.next_graph);
        self.slots.insert(index, Slot::new(id, name, session));
        self.next_graph = next;
        self.push(
            Change::Presence {
                index,
                absent: None,
            },
            after,
        );
        Ok(id)
    }

    pub(in crate::studio::workspace) fn rename_graph(
        &mut self,
        graph: GraphId,
        name: &str,
    ) -> Result<(), StructureError> {
        let index = self.index(graph)?;
        self.admit_name(name, Some(graph))?;
        let after = self.prepare_step()?;
        let slot = self.slots.get_mut(index).ok_or(GraphError::StaleRevision)?;
        if &*slot.name == name {
            return Err(GraphError::NoChange.into());
        }
        let other = std::mem::replace(&mut slot.name, name.into());
        self.push(Change::Name { graph, other }, after);
        Ok(())
    }

    pub(in crate::studio::workspace) fn delete_graph(
        &mut self,
        graph: GraphId,
    ) -> Result<(), StructureError> {
        let index = self.index(graph)?;
        if self.slots.len() == 1 {
            return Err(StructureError::LastGraph);
        }
        let after = self.prepare_step()?;
        let absent = Some(Box::new(self.slots.remove(index)));
        self.push(Change::Presence { index, absent }, after);
        Ok(())
    }

    fn index(&self, graph: GraphId) -> Result<usize, GraphError> {
        self.slots
            .iter()
            .position(|slot| slot.id == graph)
            .ok_or(GraphError::StaleRevision)
    }

    /// Everything that can fail about recording a structural step.
    fn prepare_step(&mut self) -> Result<u64, GraphError> {
        self.history
            .try_reserve(1)
            .map_err(|_| GraphError::Capacity)?;
        self.next_token.checked_add(1).ok_or(GraphError::Exhausted)
    }

    fn push(&mut self, change: Change, after: u64) {
        let before = self.structure;
        self.history.truncate(self.cursor);
        self.history.push(Step::Structure {
            change,
            before,
            after,
        });
        self.cursor += 1;
        self.structure = after;
        self.next_token = after;
    }

    /// Undo the newest step of this document. Returns the graph it left
    /// changed and present, if there is one.
    pub(in crate::studio::workspace) fn undo(&mut self) -> Result<Option<GraphId>, GraphError> {
        let index = self.cursor.checked_sub(1).ok_or(GraphError::NoChange)?;
        let touched = self.toggle(index, true)?;
        self.cursor = index;
        Ok(touched)
    }

    pub(in crate::studio::workspace) fn redo(&mut self) -> Result<Option<GraphId>, GraphError> {
        let touched = self.toggle(self.cursor, false)?;
        self.cursor += 1;
        Ok(touched)
    }

    fn toggle(&mut self, index: usize, backwards: bool) -> Result<Option<GraphId>, GraphError> {
        let slots = &mut self.slots;
        let step = self.history.get_mut(index).ok_or(GraphError::NoChange)?;
        let (change, token) = match step {
            Step::Graph(graph) => {
                let graph = *graph;
                let slot = slots.iter_mut().find(|slot| slot.id == graph);
                let session = &mut slot.ok_or(GraphError::StaleRevision)?.session;
                let revision = session.revision();
                if backwards {
                    session.undo(revision)?;
                } else {
                    session.redo(revision)?;
                }
                return Ok(Some(graph));
            }
            Step::Structure {
                change,
                before,
                after,
            } => (change, if backwards { *before } else { *after }),
        };
        let touched = match change {
            Change::Name { graph, other } => {
                let slot = slots.iter_mut().find(|slot| slot.id == *graph);
                std::mem::swap(&mut slot.ok_or(GraphError::StaleRevision)?.name, other);
                Some(*graph)
            }
            Change::Presence { index, absent } => match absent.take() {
                Some(mut slot) => {
                    // Messages addressed to the graph as it was before it left
                    // must not reach it once it is back.
                    let admitted = slots
                        .try_reserve(1)
                        .map_err(|_| GraphError::Capacity)
                        .and_then(|()| slot.session.renew());
                    if let Err(error) = admitted {
                        *absent = Some(slot);
                        return Err(error);
                    }
                    let id = slot.id;
                    slots.insert((*index).min(slots.len()), *slot);
                    Some(id)
                }
                None if *index < slots.len() => {
                    *absent = Some(Box::new(slots.remove(*index)));
                    None
                }
                None => return Err(GraphError::StaleRevision),
            },
        };
        self.structure = token;
        Ok(touched)
    }
}
