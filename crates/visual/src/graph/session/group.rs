use super::{Change, GraphError, Revision, Session};
use crate::graph::fragment::{FramePaste, validate_selection};
use crate::graph::slots::{Held, Slot};
use crate::graph::{EdgeId, Endpoint, Fragment, MAX_EDGES, Node, NodeId, Position, ValueType};

impl Session {
    pub fn move_nodes(
        &mut self,
        expected: Revision,
        mut moves: Vec<(NodeId, Position)>,
    ) -> Result<(), GraphError> {
        let revision = self.admit_edit(expected)?;
        moves.sort_unstable_by_key(|(id, _)| *id);
        if moves
            .windows(2)
            .any(|pair| matches!(pair, [(a, _), (b, _)] if a == b))
        {
            return Err(GraphError::InvalidSelection);
        }
        for (id, _) in &moves {
            self.graph.node(*id).ok_or(GraphError::MissingNode)?;
        }
        moves.retain(|(id, position)| {
            self.graph
                .node(*id)
                .is_some_and(|node| node.position() != *position)
        });
        if moves.is_empty() {
            return Err(GraphError::NoChange);
        }
        self.record(Change::Moves(moves), revision)
    }

    pub fn delete_nodes(&mut self, expected: Revision, ids: &[NodeId]) -> Result<(), GraphError> {
        let revision = self.admit_edit(expected)?;
        validate_selection(&self.graph, ids)?;
        let mut nodes = Vec::new();
        nodes
            .try_reserve_exact(ids.len())
            .map_err(|_| GraphError::Capacity)?;
        nodes.extend(ids.iter().map(|id| (*id, None)));
        let gone = |id: NodeId| ids.binary_search(&id).is_ok();
        let outgoing = self.slots_where(|slot, link| {
            !gone(slot.node) && (gone(link.from.node) || gone(link.to.node))
        })?;
        self.record(
            Change::GroupPresence {
                nodes,
                outgoing,
                literals: Vec::new(),
            },
            revision,
        )
    }

    pub fn disconnect_nodes(
        &mut self,
        expected: Revision,
        ids: &[NodeId],
    ) -> Result<(), GraphError> {
        let revision = self.admit_edit(expected)?;
        validate_selection(&self.graph, ids)?;
        let slots = self.slots_where(|_, link| {
            ids.binary_search(&link.from.node).is_ok() || ids.binary_search(&link.to.node).is_ok()
        })?;
        if slots.is_empty() {
            return Err(GraphError::NoChange);
        }
        self.record(Change::Disconnect(slots), revision)
    }

    pub fn paste_fragment(
        &mut self,
        expected: Revision,
        fragment: &Fragment,
        position: Position,
    ) -> Result<Vec<NodeId>, GraphError> {
        let revision = self.admit_edit(expected)?;
        let start = self.graph.nodes.len();
        let end = start
            .checked_add(fragment.nodes.len())
            .ok_or(GraphError::Exhausted)?;
        if end > self.node_limit {
            return Err(GraphError::Capacity);
        }
        if self.graph.link_count() + fragment.links.len() > MAX_EDGES {
            return Err(GraphError::TooManyConnections);
        }
        let mut next_edge = self.next_edge;
        let mut nodes = Vec::new();
        let mut ids = Vec::new();
        nodes
            .try_reserve_exact(fragment.nodes.len())
            .map_err(|_| GraphError::Capacity)?;
        ids.try_reserve_exact(fragment.nodes.len())
            .map_err(|_| GraphError::Capacity)?;
        for (index, template) in fragment.nodes.iter().enumerate() {
            let id = NodeId(start + index);
            let x = i64::from(position.x()) + i64::from(template.position().x())
                - i64::from(fragment.origin().x());
            let y = i64::from(position.y()) + i64::from(template.position().y())
                - i64::from(fragment.origin().y());
            let position = Position::new(
                i32::try_from(x).map_err(|_| GraphError::Exhausted)?,
                i32::try_from(y).map_err(|_| GraphError::Exhausted)?,
            );
            nodes.push((
                id,
                Some(Node::from_template(
                    id,
                    template.clone(),
                    position,
                    revision,
                )?),
            ));
            ids.push(id);
        }
        // A captured induced subgraph preserves data acyclicity and execution
        // cardinality. Its contracts may have changed since the capture, so each
        // link is admitted again. Remap identities exactly once.
        for link in &fragment.links {
            let from = Endpoint {
                node: *ids.get(link.from).ok_or(GraphError::MissingNode)?,
                pin: link.output,
            };
            let to = Endpoint {
                node: *ids.get(link.to).ok_or(GraphError::MissingNode)?,
                pin: link.input,
            };
            let at = |index: usize| {
                let (_, node) = nodes.get(index)?;
                node.as_ref()
            };
            let source = at(link.from).ok_or(GraphError::MissingNode)?;
            let output = source
                .output_type(link.output)
                .ok_or(GraphError::InvalidPin)?;
            let target = at(link.to).ok_or(GraphError::MissingNode)?;
            let input = target
                .input_type(link.input)
                .ok_or(GraphError::InvalidPin)?;
            let ty = self.graph.nominals.offered(output, input)?;
            if source.is_missing() || target.is_missing() || ty == ValueType::Unknown {
                return Err(GraphError::Unresolved);
            }
            let (slot, far) = Slot::of(from, to, ty);
            let owner = nodes.get_mut(slot.node.0 - start);
            let (_, owner) = owner.ok_or(GraphError::MissingNode)?;
            let owner = owner.as_mut().ok_or(GraphError::MissingNode)?;
            next_edge = next_edge.checked_add(1).ok_or(GraphError::Exhausted)?;
            let mut held = Some(Held {
                id: EdgeId(next_edge),
                far,
            });
            owner.slots.swap(slot.side, slot.pin, &mut held);
            if held.is_some() {
                return Err(GraphError::Contended);
            }
        }
        let frames = FramePaste::of(fragment, position)?;
        let frames = self.pasted_frames(&frames, &ids, revision)?;
        // All fallible admission and resource preparation precede publication.
        self.room_for_nodes(end)?;
        self.graph.nodes.resize_with(end, || None);
        self.visited.resize(end, false);
        let change = Change::GroupPresence {
            nodes,
            outgoing: Vec::new(),
            literals: Vec::new(),
        };
        self.record_with_frames(change, frames, revision)?;
        self.next_edge = next_edge;
        Ok(ids)
    }
}
