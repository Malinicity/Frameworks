//! One recorded change that combines node and link edits, for operations a
//! document performs on behalf of a declaration.

use super::{Change, GraphError, Revision, Session, SlotChange};
use crate::graph::node::Incoming;
use crate::graph::{EdgeId, Endpoint, Literal, MAX_EDGES, Node, NodeId, NodeTemplate, Pin};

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
    /// Inputs of surviving nodes whose connection is removed.
    pub disconnect: Vec<Endpoint>,
    pub insert: Vec<NodeTemplate>,
    pub connect: Vec<(Wire, Wire)>,
    /// Replacement values for surviving literal nodes.
    pub literals: Vec<(NodeId, Literal)>,
}

/// A rewrite with everything that can fail about it already done. Publishing
/// it is the only thing left, so a document can prepare every graph a change
/// touches before it alters the first one.
pub(crate) struct Staged {
    change: Change,
    revision: Revision,
    next_edge: u64,
    end: usize,
    inserted: Vec<NodeId>,
}

impl Rewrite {
    /// Whether the connection arriving at `to` from `from` goes away.
    fn removes(&self, from: NodeId, to: Endpoint) -> bool {
        self.delete.contains(&from)
            || self.delete.contains(&to.node)
            || self.disconnect.contains(&to)
    }

    pub fn is_empty(&self) -> bool {
        self.delete.is_empty()
            && self.disconnect.is_empty()
            && self.insert.is_empty()
            && self.connect.is_empty()
            && self.literals.is_empty()
    }
}

impl Session {
    /// Whether [`Session::rewrite`] would find room and valid targets for
    /// `rewrite`. Changes nothing, so a document can ask every session first.
    pub(crate) fn admits(&self, rewrite: &Rewrite) -> Result<(), GraphError> {
        self.admit_edit(self.revision)?;
        for id in &rewrite.delete {
            self.graph.node(*id).ok_or(GraphError::MissingNode)?;
        }
        for endpoint in &rewrite.disconnect {
            self.graph
                .node(endpoint.node)
                .ok_or(GraphError::MissingNode)?;
        }
        for (id, value) in &rewrite.literals {
            let node = self.graph.node(*id).ok_or(GraphError::MissingNode)?;
            let held = node.literal().ok_or(GraphError::InvalidLiteral)?;
            if held.data_type() != value.data_type() || value.admit().is_err() {
                return Err(GraphError::InvalidLiteral);
            }
        }
        let total = self.graph.nodes.len().checked_add(rewrite.insert.len());
        if total.is_none_or(|total| total > self.node_limit) {
            return Err(GraphError::Capacity);
        }
        if !rewrite.connect.is_empty() {
            let edges = self.graph.edges();
            let removed = edges
                .filter(|link| rewrite.removes(link.from.node, link.to))
                .count();
            if self.graph.link_count() - removed + rewrite.connect.len() > MAX_EDGES {
                return Err(GraphError::TooManyConnections);
            }
        }
        let links = u64::try_from(rewrite.connect.len()).map_err(|_| GraphError::Exhausted)?;
        self.next_edge
            .checked_add(links)
            .ok_or(GraphError::Exhausted)?;
        for (from, to) in &rewrite.connect {
            let output = self.wire_output(rewrite, *from)?;
            let input = match *to {
                Wire::Existing(endpoint) => self
                    .graph
                    .node(endpoint.node)
                    .and_then(|node| node.input_type(endpoint.pin)),
                Wire::Inserted(index, pin) => rewrite
                    .insert
                    .get(index)
                    .and_then(|template| template.contract().input(pin))
                    .map(|spec| spec.ty),
            };
            if output != input.ok_or(GraphError::InvalidPin)? {
                return Err(GraphError::IncompatibleType);
            }
        }
        Ok(())
    }

    fn wire_output(
        &self,
        rewrite: &Rewrite,
        wire: Wire,
    ) -> Result<crate::graph::ValueType, GraphError> {
        let found = match wire {
            Wire::Existing(endpoint) => self
                .graph
                .node(endpoint.node)
                .and_then(|node| node.output_type(endpoint.pin)),
            Wire::Inserted(index, pin) => rewrite
                .insert
                .get(index)
                .and_then(|template| template.contract().output(pin))
                .map(|spec| spec.ty),
        };
        found.ok_or(GraphError::InvalidPin)
    }

    /// Prepare `rewrite` as one history entry. The graph, its history and its
    /// counters are untouched until the result is published.
    pub(crate) fn stage(&self, rewrite: Rewrite) -> Result<Staged, GraphError> {
        let revision = self.admit_edit(self.revision)?;
        self.admits(&rewrite)?;
        let start = self.graph.nodes.len();
        let resolve = |wire: Wire| match wire {
            Wire::Existing(endpoint) => endpoint,
            Wire::Inserted(index, pin) => Endpoint {
                node: NodeId(start + index),
                pin,
            },
        };
        let mut nodes: Vec<(NodeId, Option<Node>)> = Vec::new();
        let mut outgoing: Vec<SlotChange> = Vec::new();
        let mut inserted = Vec::new();
        for (index, template) in rewrite.insert.into_iter().enumerate() {
            let id = NodeId(start + index);
            let position = template.position();
            let node = Node::from_template(id, template, position, revision)?;
            nodes.push((id, Some(node)));
            inserted.push(id);
        }
        let mut next_edge = self.next_edge;
        for (from, to) in rewrite.connect {
            next_edge += 1;
            let mut link = Some(Incoming {
                id: EdgeId(next_edge),
                source: resolve(from),
            });
            match to {
                Wire::Inserted(index, pin) => {
                    let node = nodes
                        .get_mut(index)
                        .and_then(|(_, node)| node.as_mut())
                        .ok_or(GraphError::MissingNode)?;
                    node.incoming.swap(pin, &mut link);
                }
                Wire::Existing(endpoint) => outgoing.push(SlotChange {
                    endpoint,
                    alternate: link,
                }),
            }
        }
        let gone = |id: NodeId| rewrite.delete.contains(&id);
        // A connection made to an existing input already replaces whatever
        // arrived there; clearing that input as well would undo it.
        let replaced: Vec<Endpoint> = outgoing.iter().map(|change| change.endpoint).collect();
        let mut cleared: Vec<Endpoint> = rewrite.disconnect;
        for link in self.graph.edges() {
            if gone(link.from.node) {
                cleared.push(link.to);
            }
        }
        cleared.retain(|endpoint| !gone(endpoint.node) && !replaced.contains(endpoint));
        cleared.sort_unstable_by_key(|endpoint| endpoint.node);
        cleared.dedup();
        outgoing.extend(cleared.into_iter().map(|endpoint| SlotChange {
            endpoint,
            alternate: None,
        }));
        nodes.extend(rewrite.delete.iter().map(|id| (*id, None)));
        Ok(Staged {
            change: Change::GroupPresence {
                nodes,
                outgoing,
                literals: rewrite
                    .literals
                    .into_iter()
                    .map(|(id, value)| (id, Some(value)))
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
        self.record(staged.change, staged.revision)?;
        self.next_edge = staged.next_edge;
        Ok(staged.inserted)
    }

    /// Replace the derived contracts of nodes that refer to declarations.
    /// Returns whether any node now presents itself differently. A session
    /// without a revision left to show the change keeps what it had.
    pub(crate) fn refresh(
        &mut self,
        resolve: impl Fn(crate::graph::Kind) -> Option<std::sync::Arc<crate::graph::Contract>>,
    ) -> bool {
        let Ok(revision) = self.next_revision(self.revision) else {
            return false;
        };
        let mut changed = false;
        for node in self.graph.nodes.iter_mut().flatten() {
            if !node.kind.is_resolved() {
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
