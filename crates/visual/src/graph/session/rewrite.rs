//! One recorded change that combines node and link edits, for operations a
//! document performs on behalf of a declaration.

mod admission;

use super::{Change, GraphError, Revision, Session, SlotChange};
use crate::graph::fragment::FramePaste;
use crate::graph::slots::Held;
use crate::graph::{
    Contract, EdgeId, Endpoint, Given, Kind, Literal, Node, NodeId, NodeTemplate, Nominals, Pin,
};
use std::sync::Arc;

/// One end of a connection a rewrite creates.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Wire {
    Existing(Endpoint),
    /// A pin of the node at this index of [`Rewrite::insert`].
    Inserted(usize, Pin),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Rewrite {
    pub delete: Vec<NodeId>,
    /// Connections that are removed, each named by its output and its input.
    pub disconnect: Vec<(Endpoint, Endpoint)>,
    pub insert: Vec<NodeTemplate>,
    /// Connections that are being made: every type they name must be declared.
    pub connect: Vec<(Wire, Wire)>,
    /// Connections the document already holds, re-created between the nodes
    /// that take over their ends. They keep a type that is no longer declared.
    pub moved: Vec<(Wire, Wire)>,
    /// Replacement values for surviving literal nodes.
    pub literals: Vec<(NodeId, Literal)>,
    /// Replacement values for the inputs of surviving nodes.
    pub given: Vec<(NodeId, Given)>,
    /// Comment frames around inserted nodes.
    pub frames: FramePaste,
    /// Nodes that leave, each with the index of the inserted one that takes
    /// its place in the comment frames it was in.
    pub heirs: Vec<(NodeId, usize)>,
}

/// A rewrite with everything that can fail about it already done. Publishing
/// it is the only thing left, so a document can prepare every graph a change
/// touches before it alters the first one.
pub(crate) struct Staged {
    /// What is changed beside the nodes that come and go.
    frames: Vec<Change>,
    change: Change,
    revision: Revision,
    next_edge: u64,
    end: usize,
    inserted: Vec<NodeId>,
}

impl Rewrite {
    pub fn is_empty(&self) -> bool {
        self.delete.is_empty()
            && self.disconnect.is_empty()
            && self.insert.is_empty()
            && self.connect.is_empty()
            && self.moved.is_empty()
            && self.literals.is_empty()
            && self.given.is_empty()
            && self.frames.is_empty()
    }
}

impl Session {
    /// [`Session::stage_with`] for a rewrite that changes no declaration.
    #[cfg(test)]
    pub(crate) fn admits(&self, rewrite: &Rewrite) -> Result<(), GraphError> {
        let nominals = Arc::clone(&self.graph.nominals);
        self.stage_with(rewrite.clone(), |_| None, &nominals)
            .map(drop)
    }

    /// Prepare `rewrite` as one history entry, admitted as the graph it leaves
    /// behind. `declared` gives the contract a kind will present when the
    /// declarations change with the rewrite. The graph, its history and its
    /// counters are untouched until the result is published.
    pub(crate) fn stage_with(
        &self,
        mut rewrite: Rewrite,
        declared: impl Fn(Kind) -> Option<Arc<Contract>>,
        nominals: &Nominals,
    ) -> Result<Staged, GraphError> {
        let revision = self.admit_edit(self.revision)?;
        rewrite.delete.sort_unstable();
        rewrite.delete.dedup();
        let writes = admission::writes(self, &rewrite, &declared, nominals)?;
        let start = self.graph.nodes.len();
        let mut nodes: Vec<(NodeId, Option<Node>)> = Vec::new();
        let mut inserted = Vec::new();
        for (index, template) in rewrite.insert.into_iter().enumerate() {
            let id = NodeId(start + index);
            let position = template.position();
            let node = Node::from_template(id, template, position, revision)?;
            nodes.push((id, Some(node)));
            inserted.push(id);
        }
        let mut outgoing: Vec<SlotChange> = Vec::new();
        let mut next_edge = self.next_edge;
        for (slot, far) in writes.added {
            next_edge = next_edge.checked_add(1).ok_or(GraphError::Exhausted)?;
            let mut held = Some(Held {
                id: EdgeId(next_edge),
                far,
            });
            match slot.node.0.checked_sub(start) {
                Some(index) => {
                    let node = nodes.get_mut(index).and_then(|(_, node)| node.as_mut());
                    let node = node.ok_or(GraphError::MissingNode)?;
                    node.slots.swap(slot.side, slot.pin, &mut held);
                }
                None => outgoing.push(SlotChange {
                    slot,
                    alternate: held,
                }),
            }
        }
        outgoing.extend(writes.cleared.into_iter().map(|slot| SlotChange {
            slot,
            alternate: None,
        }));
        nodes.extend(rewrite.delete.iter().map(|id| (*id, None)));
        let mut frames = self.pasted_frames(&rewrite.frames, &inserted, revision)?;
        frames.extend(self.inherited_frames(&rewrite.heirs, &inserted)?);
        let given = rewrite.given.into_iter();
        frames.extend(given.map(|(id, alternate)| Change::Given { id, alternate }));
        Ok(Staged {
            frames,
            change: Change::GroupPresence {
                nodes,
                outgoing,
                literals: rewrite
                    .literals
                    .into_iter()
                    .map(|(id, value)| (id, Some(Box::new(value))))
                    .collect(),
            },
            revision,
            next_edge,
            end: start + inserted.len(),
            inserted,
        })
    }

    /// Record a staged rewrite. Returns the inserted identities.
    pub(crate) fn publish(&mut self, staged: Staged) -> Result<Vec<NodeId>, GraphError> {
        if staged.revision != self.next_revision(self.revision)? {
            return Err(GraphError::StaleRevision);
        }
        // Room for every admitted slot was reserved when the session was built.
        self.graph.nodes.resize_with(staged.end, || None);
        self.visited.resize(staged.end, false);
        self.record_with_frames(staged.change, staged.frames, staged.revision)?;
        self.next_edge = staged.next_edge;
        Ok(staged.inserted)
    }

    /// Replace the derived contracts of nodes that refer to declarations.
    /// Returns whether any node now presents itself differently. A session
    /// without a revision left to show the change keeps what it had.
    pub(crate) fn refresh(
        &mut self,
        resolve: impl Fn(Kind) -> Option<Arc<Contract>>,
        nominals: &Arc<Nominals>,
    ) -> bool {
        self.graph.nominals = Arc::clone(nominals);
        let Ok(revision) = self.next_revision(self.revision) else {
            return false;
        };
        let mut changed = false;
        for node in self.graph.nodes.iter_mut().flatten() {
            // What is not known has only the ports its connections gave it.
            if !node.kind.is_resolved() || matches!(node.kind, Kind::Unknown(_)) {
                continue;
            }
            let Some(contract) = resolve(node.kind) else {
                continue;
            };
            if node.resolved.as_deref() != Some(&*contract) {
                node.resolved = Some(contract);
                changed = true;
            }
        }
        if changed {
            self.revision = revision;
            for node in self.graph.nodes.iter_mut().flatten() {
                if node.kind.is_resolved() {
                    node.appearance = revision;
                }
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests;
