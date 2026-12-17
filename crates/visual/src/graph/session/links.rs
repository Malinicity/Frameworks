//! Admission of one new connection.

use super::{Change, GraphError, Session, SlotChange};
use crate::graph::node::Incoming;
use crate::graph::{EdgeId, Endpoint, MAX_EDGES, NodeId, ValueType};

impl Session {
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
            for (pin, link) in node.incoming.iter() {
                if node.input_type(pin) == Some(ValueType::Execution) {
                    continue;
                }
                let seen = self
                    .visited
                    .get_mut(link.source.node.0)
                    .ok_or(GraphError::MissingNode)?;
                if !*seen {
                    *seen = true;
                    // Each allocated node ID is admitted at most once.
                    self.pending.push(link.source.node);
                }
            }
        }
        Ok(false)
    }

    pub(super) fn connect(&mut self, from: Endpoint, to: Endpoint) -> Result<Change, GraphError> {
        let ty = self.graph.connection_type(from, to)?;
        if self
            .graph
            .incoming(to)?
            .is_some_and(|link| link.source == from)
        {
            return Err(GraphError::NoChange);
        }
        if ty != ValueType::Execution && self.data_cycle(from.node, to.node)? {
            return Err(GraphError::DataCycle);
        }
        let displaced = if ty == ValueType::Execution {
            self.graph
                .edges()
                .find(|link| link.from == from && link.to != to)
                .map(|link| SlotChange {
                    endpoint: link.to,
                    alternate: None,
                })
        } else {
            None
        };
        // Replacing what an input holds, or moving an execution wire, adds nothing.
        let adds = self.graph.incoming(to)?.is_none() && displaced.is_none();
        if adds && self.graph.link_count() >= MAX_EDGES {
            return Err(GraphError::TooManyConnections);
        }
        let next = self.next_edge.checked_add(1).ok_or(GraphError::Exhausted)?;
        self.next_edge = next;
        Ok(Change::Links {
            primary: SlotChange {
                endpoint: to,
                alternate: Some(Incoming {
                    id: EdgeId(next),
                    source: from,
                }),
            },
            displaced,
        })
    }
}
