//! One history per document. A graph edit stays a delta in its session and the
//! history remembers which graph recorded it; a change of structure or of
//! declarations carries its own deltas and may span several graphs.
//!
//! Every step is admitted in full before it alters anything: a refused commit,
//! undo or redo leaves content, revisions and both directions of history as
//! they were.

#[cfg(test)]
mod tests;

use super::{Authoring, Slot};
use crate::document::GraphId;
use crate::graph::{Counters, GraphError, Revision, Session};
use crate::semantic::Symbols;

/// Steps one document can undo. Room for all of them is reserved up front, so
/// recording an edit never grows the history.
pub const HISTORY_STEPS: usize = 16_384;
/// Of those, the steps that change graphs or declarations. Each may hold a
/// whole symbol table or a deleted graph, so they have a budget of their own.
pub const STRUCTURE_STEPS: usize = 4_096;

pub(super) enum Change {
    /// The slot is held here while it is not part of the document.
    Presence {
        index: usize,
        graph: GraphId,
        absent: Option<Box<Slot>>,
    },
    /// Holds whichever of the two names is not in use.
    Name { graph: GraphId, other: Box<str> },
}

/// The changes of a transaction in the order a move makes them.
fn ordered(count: usize, backwards: bool) -> impl Iterator<Item = usize> {
    (0..count).map(move |at| if backwards { count - 1 - at } else { at })
}

pub(super) struct Transaction {
    pub changes: Vec<Change>,
    /// Graphs whose sessions each recorded one entry for this transaction.
    pub sessions: Vec<GraphId>,
    /// Whichever of the two symbol tables is not in use.
    pub symbols: Option<Symbols>,
    pub before: u64,
    pub after: u64,
}

pub(super) enum Step {
    /// One edit recorded in the session of this graph.
    Graph {
        graph: GraphId,
        /// Whether the edit changed what the program means.
        semantic: bool,
    },
    Transaction(Box<Transaction>),
}

impl Authoring {
    pub const fn can_undo(&self) -> bool {
        self.cursor > 0
    }

    pub fn can_redo(&self) -> bool {
        self.cursor < self.history.len()
    }

    /// The newest step in effect, if it changed structure or declarations. It
    /// is identified for as long as the document is open.
    pub fn newest_change(&self) -> Option<u64> {
        match self.history.get(self.cursor.checked_sub(1)?)? {
            Step::Transaction(transaction) => Some(transaction.after),
            Step::Graph { .. } => None,
        }
    }

    /// Whether the change identified by `change` is in effect: it has been
    /// made and not undone.
    pub fn includes(&self, change: u64) -> bool {
        let mut done = self.history.iter().take(self.cursor);
        done.any(|step| matches!(step, Step::Transaction(t) if t.after == change))
    }

    /// Drop the steps a new edit makes unreachable, including the deltas they
    /// keep inside graph sessions. Deleted graphs they hold are freed with them.
    pub(super) fn branch(&mut self) {
        for step in self.history.drain(self.cursor..) {
            let mut release = |graph: GraphId| {
                if let Some(slot) = self.slots.iter_mut().find(|slot| slot.id == graph) {
                    slot.session.discard_redo();
                }
            };
            match step {
                Step::Graph { graph, .. } => release(graph),
                Step::Transaction(transaction) => {
                    transaction.sessions.iter().copied().for_each(release);
                }
            }
        }
    }

    /// Whether one more step of any kind fits after the cursor.
    pub(super) fn admit_step(&mut self) -> Result<(), GraphError> {
        if self.cursor >= HISTORY_STEPS {
            return Err(GraphError::HistoryFull);
        }
        self.history
            .try_reserve(1)
            .map_err(|_| GraphError::Capacity)
    }

    /// Everything that can fail about recording a transaction.
    pub(super) fn prepare_step(&mut self) -> Result<u64, GraphError> {
        self.admit_step()?;
        let kept = self.history.iter().take(self.cursor);
        let structural = kept.filter(|step| matches!(step, Step::Transaction(_)));
        if structural.count() >= STRUCTURE_STEPS {
            return Err(GraphError::HistoryFull);
        }
        self.stamp.checked_add(1).ok_or(GraphError::Exhausted)?;
        self.next_token.checked_add(1).ok_or(GraphError::Exhausted)
    }

    pub(super) fn push(
        &mut self,
        changes: Vec<Change>,
        sessions: Vec<GraphId>,
        symbols: Option<Symbols>,
        after: u64,
    ) {
        let before = self.structure;
        self.branch();
        self.history.push(Step::Transaction(Box::new(Transaction {
            changes,
            sessions,
            symbols,
            before,
            after,
        })));
        self.cursor += 1;
        self.structure = after;
        self.next_token = after;
        self.stamp += 1;
        self.semantic_stamp = self.stamp;
    }

    /// Undo the newest step of this document. Returns the graph it left
    /// changed and present, if there is one.
    pub fn undo(&mut self) -> Result<Option<GraphId>, GraphError> {
        let index = self.cursor.checked_sub(1).ok_or(GraphError::NoChange)?;
        let stamp = self.stamp.checked_add(1).ok_or(GraphError::Exhausted)?;
        let semantic = self.means_something(index);
        let touched = self.travel(index, true)?;
        self.cursor = index;
        self.stamp = stamp;
        if semantic {
            self.semantic_stamp = stamp;
        }
        Ok(touched)
    }

    pub fn redo(&mut self) -> Result<Option<GraphId>, GraphError> {
        let stamp = self.stamp.checked_add(1).ok_or(GraphError::Exhausted)?;
        let semantic = self.means_something(self.cursor);
        let touched = self.travel(self.cursor, false)?;
        self.cursor += 1;
        self.stamp = stamp;
        if semantic {
            self.semantic_stamp = stamp;
        }
        Ok(touched)
    }

    /// Whether the step at `index` changes what the program means.
    fn means_something(&self, index: usize) -> bool {
        !matches!(
            self.history.get(index),
            Some(Step::Graph {
                semantic: false,
                ..
            })
        )
    }

    /// Every session of `graph`, whether it is part of the document or held
    /// by the history.
    fn sessions_of(&self, graph: GraphId) -> impl Iterator<Item = &Session> {
        let held = self.history.iter().filter_map(|step| match step {
            Step::Transaction(transaction) => Some(&transaction.changes),
            Step::Graph { .. } => None,
        });
        let absent = held.flatten().filter_map(|change| match change {
            Change::Presence {
                absent: Some(slot), ..
            } => Some(&**slot),
            _ => None,
        });
        let slots = self.slots.iter().chain(absent);
        let same = slots.filter(move |slot| slot.id == graph);
        same.map(|slot| &slot.session)
    }

    /// The newest revision any session of `graph` has reached.
    pub(super) fn latest_revision(&self, graph: GraphId) -> Option<Revision> {
        let revisions = self.sessions_of(graph).map(Session::revision);
        revisions.max_by_key(|revision| revision.number())
    }

    /// The identities any session of `graph` has assigned.
    pub(super) fn assigned(&self, graph: GraphId) -> Counters {
        let mut highest = Counters::default();
        for counters in self.sessions_of(graph).map(Session::counters) {
            highest.nodes = highest.nodes.max(counters.nodes);
            highest.edges = highest.edges.max(counters.edges);
            highest.frames = highest.frames.max(counters.frames);
        }
        highest
    }

    /// Whether every part of `transaction` can move, in the order
    /// [`Authoring::travel`] moves it. Changes nothing.
    fn admits_travel(&self, transaction: &Transaction, backwards: bool) -> Result<(), GraphError> {
        for graph in &transaction.sessions {
            let session = self.session(*graph).ok_or(GraphError::StaleRevision)?;
            // One revision for the entry and one for the contracts it changes.
            session.admits_travel(2, Some(backwards))?;
        }
        for slot in &self.slots {
            if !transaction.sessions.contains(&slot.id) {
                slot.session.admits_travel(1, None)?;
            }
        }
        let mut present = Vec::new();
        present
            .try_reserve_exact(self.slots.len() + transaction.changes.len())
            .map_err(|_| GraphError::Capacity)?;
        present.extend(self.slots.iter().map(|slot| slot.id));
        for at in ordered(transaction.changes.len(), backwards) {
            match transaction
                .changes
                .get(at)
                .ok_or(GraphError::StaleRevision)?
            {
                Change::Presence {
                    index,
                    graph,
                    absent: Some(slot),
                } => {
                    if slot.id != *graph || present.contains(graph) || *index > present.len() {
                        return Err(GraphError::StaleRevision);
                    }
                    slot.session.admits_travel(2, None)?;
                    present.insert(*index, *graph);
                }
                Change::Presence {
                    index,
                    graph,
                    absent: None,
                } => {
                    if present.get(*index) != Some(graph) {
                        return Err(GraphError::StaleRevision);
                    }
                    present.remove(*index);
                }
                Change::Name { graph, .. } => {
                    if !present.contains(graph) {
                        return Err(GraphError::StaleRevision);
                    }
                }
            }
        }
        Ok(())
    }

    fn travel(&mut self, index: usize, backwards: bool) -> Result<Option<GraphId>, GraphError> {
        let step = self.history.get(index).ok_or(GraphError::NoChange)?;
        if let Step::Transaction(transaction) = step {
            self.admits_travel(transaction, backwards)?;
            let room = transaction.changes.len();
            self.slots
                .try_reserve(room)
                .map_err(|_| GraphError::Capacity)?;
        }
        let slots = &mut self.slots;
        let step = self.history.get_mut(index).ok_or(GraphError::NoChange)?;
        let transaction = match step {
            Step::Graph { graph, .. } => {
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
            Step::Transaction(transaction) => transaction,
        };
        for change in transaction.changes.iter_mut() {
            if let Change::Presence {
                absent: Some(slot), ..
            } = change
            {
                // Messages addressed to the graph as it was before it left, or
                // to the one that held its place, must not reach it.
                match slots.iter().find(|present| present.id == slot.id) {
                    Some(leaving) => {
                        slot.session.raise_counters(leaving.session.counters())?;
                        slot.session.renew_past(leaving.session.revision())?;
                    }
                    None => slot.session.renew()?,
                }
            }
        }
        for graph in &transaction.sessions {
            let slot = slots.iter_mut().find(|slot| slot.id == *graph);
            let session = &mut slot.ok_or(GraphError::StaleRevision)?.session;
            let revision = session.revision();
            if backwards {
                session.undo(revision)?;
            } else {
                session.redo(revision)?;
            }
        }
        let mut touched = transaction.sessions.first().copied();
        let count = transaction.changes.len();
        for at in ordered(count, backwards) {
            let change = transaction.changes.get_mut(at);
            let change = change.ok_or(GraphError::StaleRevision)?;
            match change {
                Change::Name { graph, other } => {
                    let slot = slots.iter_mut().find(|slot| slot.id == *graph);
                    let slot = slot.ok_or(GraphError::StaleRevision)?;
                    std::mem::swap(&mut slot.name, other);
                    touched = Some(*graph);
                }
                Change::Presence { index, absent, .. } => match absent.take() {
                    Some(slot) => {
                        touched = Some(slot.id);
                        slots.insert(*index, *slot);
                    }
                    None if *index < slots.len() => {
                        let slot = slots.remove(*index);
                        if touched == Some(slot.id) {
                            touched = None;
                        }
                        *absent = Some(Box::new(slot));
                    }
                    None => return Err(GraphError::StaleRevision),
                },
            }
        }
        if let Some(symbols) = &mut transaction.symbols {
            std::mem::swap(&mut self.symbols, symbols);
        }
        self.structure = if backwards {
            transaction.before
        } else {
            transaction.after
        };
        self.refresh();
        Ok(touched)
    }
}
