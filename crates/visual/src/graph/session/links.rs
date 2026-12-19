//! Admission of one new connection and removal of existing ones.

use super::{Change, DisconnectScope, GraphError, Session, SlotChange};
use crate::graph::slots::{Held, Side, Slot};
use crate::graph::{EdgeId, Endpoint, Given, Link, Literal, MAX_EDGES, NodeId, ValueType};

impl Session {
    /// What `input` takes while nothing is connected to it.
    pub(super) fn give(
        &self,
        input: Endpoint,
        value: Option<Literal>,
    ) -> Result<Change, GraphError> {
        let node = self.known(input.node)?;
        let spec = node.contract().input(input.pin);
        let spec = spec.ok_or(GraphError::InvalidPin)?;
        if let Some(value) = &value {
            Given::fits(spec, value)?;
        }
        if node.given(input.pin) == value.as_ref() {
            return Err(GraphError::NoChange);
        }
        Ok(Change::Given {
            id: input.node,
            alternate: node.kept().with(input.pin, value),
        })
    }

    fn data_cycle(&mut self, from: NodeId, to: NodeId) -> Result<bool, GraphError> {
        self.visited.fill(false);
        self.pending.clear();
        let first = self
            .visited
            .get_mut(from.0)
            .ok_or(GraphError::MissingNode)?;
        *first = true;
        self.pending.push(from);
        while let Some(id) = self.pending.pop() {
            if id == to {
                return Ok(true);
            }
            let node = self.graph.node(id).ok_or(GraphError::MissingNode)?;
            for (side, _, held) in node.slots.iter() {
                if side != Side::Input {
                    continue;
                }
                let seen = self
                    .visited
                    .get_mut(held.far.node.0)
                    .ok_or(GraphError::MissingNode)?;
                if !*seen {
                    *seen = true;
                    // Each allocated node ID is admitted at most once.
                    self.pending.push(held.far.node);
                }
            }
        }
        Ok(false)
    }

    /// The one slot a new connection writes. A data input that is fed gives up
    /// its producer and an execution output that leads somewhere gives up its
    /// destination; no other connection is affected.
    pub(super) fn connect(&mut self, from: Endpoint, to: Endpoint) -> Result<Change, GraphError> {
        let ty = self.graph.connection_type(from, to)?;
        let (slot, far) = Slot::of(from, to, ty);
        let occupant = self.graph.held(slot);
        if occupant.is_some_and(|held| held.far == far) {
            return Err(GraphError::NoChange);
        }
        if ty != ValueType::Execution && self.data_cycle(from.node, to.node)? {
            return Err(GraphError::DataCycle);
        }
        if occupant.is_none() && self.graph.link_count() >= MAX_EDGES {
            return Err(GraphError::TooManyConnections);
        }
        let next = self.next_edge.checked_add(1).ok_or(GraphError::Exhausted)?;
        self.next_edge = next;
        Ok(Change::Link(SlotChange {
            slot,
            alternate: Some(Held {
                id: EdgeId(next),
                far,
            }),
        }))
    }

    /// Removal of the one connection from `from` to `to`.
    pub(super) fn unlink(&self, from: Endpoint, to: Endpoint) -> Result<Change, GraphError> {
        let slot = self
            .graph
            .slot_between(from, to)
            .ok_or(GraphError::NoChange)?;
        Ok(Change::Link(SlotChange {
            slot,
            alternate: None,
        }))
    }

    /// Removal of what arrives at `input`, when that is one connection. An
    /// input several paths reach is emptied by naming the connection or by
    /// asking for all of them.
    pub(super) fn disconnect(&self, input: Endpoint) -> Result<Change, GraphError> {
        let node = self.graph.node(input.node).ok_or(GraphError::MissingNode)?;
        node.input_type(input.pin).ok_or(GraphError::InvalidPin)?;
        let mut sources = self.graph.sources(input);
        match (sources.next(), sources.next()) {
            (None, _) => Err(GraphError::NoChange),
            (Some(from), None) => self.unlink(from, input),
            (Some(_), Some(_)) => Err(GraphError::SeveralConnections),
        }
    }

    /// Empty changes for the slots of every connection `predicate` selects.
    pub(super) fn slots_where(
        &self,
        predicate: impl Fn(Slot, &Link) -> bool,
    ) -> Result<Vec<SlotChange>, GraphError> {
        let selected = || {
            let owned = self.graph.owned();
            owned.filter(|(slot, link)| predicate(*slot, link))
        };
        let mut slots = Vec::new();
        slots
            .try_reserve_exact(selected().count())
            .map_err(|_| GraphError::Capacity)?;
        slots.extend(selected().map(|(slot, _)| SlotChange {
            slot,
            alternate: None,
        }));
        Ok(slots)
    }

    pub(super) fn disconnect_all(
        &self,
        scope: DisconnectScope,
    ) -> Result<(Change, Option<NodeId>), GraphError> {
        let find = |id: NodeId| self.graph.node(id).ok_or(GraphError::MissingNode);
        let id = match scope {
            DisconnectScope::Node(id) => find(id).map(|_| id)?,
            DisconnectScope::Output(endpoint) => {
                let node = find(endpoint.node)?;
                node.output_type(endpoint.pin)
                    .ok_or(GraphError::InvalidPin)?;
                endpoint.node
            }
            DisconnectScope::Input(endpoint) => {
                let node = find(endpoint.node)?;
                node.input_type(endpoint.pin)
                    .ok_or(GraphError::InvalidPin)?;
                endpoint.node
            }
        };
        let slots = self.slots_where(|_, link| scope.contains(link))?;
        if slots.is_empty() {
            return Err(GraphError::NoChange);
        }
        Ok((Change::Disconnect(slots), Some(id)))
    }
}
