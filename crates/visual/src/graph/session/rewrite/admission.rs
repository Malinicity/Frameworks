//! Admission of a rewrite as the set of writes it makes to the graph: what
//! stays, what goes, what is added and what that leaves connected.

use super::{Rewrite, Wire};
use crate::graph::session::{GraphError, Session};
use crate::graph::slots::{Side, Slot};
use crate::graph::{Contract, Endpoint, Kind, MAX_EDGES, NodeId, Nominals, ValueType};
use std::borrow::Cow;
use std::sync::Arc;

pub(super) struct Writes {
    /// Slots that receive a new connection, with its other end.
    pub added: Vec<(Slot, Endpoint)>,
    /// Slots of surviving nodes that are left empty.
    pub cleared: Vec<Slot>,
}

pub(super) fn writes(
    session: &Session,
    rewrite: &Rewrite,
    declared: &impl Fn(Kind) -> Option<Arc<Contract>>,
    nominals: &Nominals,
) -> Result<Writes, GraphError> {
    let view = View {
        session,
        rewrite,
        declared,
        nominals,
        start: session.graph.nodes.len(),
    };
    view.admit_targets()?;
    let added = view.additions()?;
    let replaced = |slot: Slot| added.iter().any(|(taken, _)| *taken == slot);
    let graph = &session.graph;
    let mut cleared = Vec::new();
    let mut removed = 0;
    let mut named = 0;
    for (slot, link) in graph.owned() {
        let disconnected = rewrite.disconnect.contains(&(link.from, link.to));
        named += usize::from(disconnected);
        let leaves = view.gone(link.from.node) || view.gone(link.to.node);
        if !(disconnected || leaves || replaced(slot)) {
            continue;
        }
        removed += 1;
        if !view.gone(slot.node) && !replaced(slot) {
            cleared.push(slot);
        }
    }
    if named != rewrite.disconnect.len() {
        return Err(GraphError::InvalidSelection);
    }
    if graph.link_count() - removed + added.len() > MAX_EDGES {
        return Err(GraphError::TooManyConnections);
    }
    view.admit_acyclic(&added, &replaced)?;
    Ok(Writes { added, cleared })
}

struct View<'a, F> {
    session: &'a Session,
    rewrite: &'a Rewrite,
    declared: &'a F,
    nominals: &'a Nominals,
    /// Identity of the first inserted node.
    start: usize,
}

impl<F: Fn(Kind) -> Option<Arc<Contract>>> View<'_, F> {
    fn gone(&self, id: NodeId) -> bool {
        self.rewrite.delete.binary_search(&id).is_ok()
    }

    fn admit_targets(&self) -> Result<(), GraphError> {
        let graph = &self.session.graph;
        for id in &self.rewrite.delete {
            graph.node(*id).ok_or(GraphError::MissingNode)?;
        }
        for (id, value) in &self.rewrite.literals {
            let node = graph.node(*id).filter(|_| !self.gone(*id));
            let held = node.ok_or(GraphError::MissingNode)?.literal();
            let held = held.ok_or(GraphError::InvalidLiteral)?;
            if held.data_type() != value.data_type() || value.admit().is_err() {
                return Err(GraphError::InvalidLiteral);
            }
        }
        for (id, given) in &self.rewrite.given {
            let node = graph.node(*id).filter(|_| !self.gone(*id));
            node.ok_or(GraphError::MissingNode)?;
            given.admit().map_err(|_| GraphError::InvalidLiteral)?;
        }
        let total = self.start.checked_add(self.rewrite.insert.len());
        if total.is_none_or(|total| total > self.session.node_limit) {
            return Err(GraphError::Capacity);
        }
        Ok(())
    }

    /// The end of a proposed connection and the ports its node will present.
    fn end(&self, wire: Wire) -> Result<(Endpoint, Cow<'_, Contract>), GraphError> {
        match wire {
            Wire::Existing(endpoint) => {
                let node = self.session.graph.node(endpoint.node);
                let node = node.filter(|_| !self.gone(endpoint.node));
                let node = node.ok_or(GraphError::MissingNode)?;
                if node.is_missing() {
                    return Err(GraphError::Unresolved);
                }
                let contract = match (self.declared)(node.kind()) {
                    Some(contract) => Cow::Owned(Arc::unwrap_or_clone(contract)),
                    None => Cow::Borrowed(node.contract()),
                };
                Ok((endpoint, contract))
            }
            Wire::Inserted(index, pin) => {
                let template = self.rewrite.insert.get(index);
                let template = template.ok_or(GraphError::MissingNode)?;
                let node = NodeId(self.start + index);
                Ok((Endpoint { node, pin }, Cow::Borrowed(template.contract())))
            }
        }
    }

    fn additions(&self) -> Result<Vec<(Slot, Endpoint)>, GraphError> {
        let mut added: Vec<(Slot, Endpoint)> = Vec::new();
        let made = self.rewrite.connect.iter().map(|wires| (wires, false));
        let moved = self.rewrite.moved.iter().map(|wires| (wires, true));
        for ((from, to), stored) in made.chain(moved) {
            let (from, source) = self.end(*from)?;
            let (to, target) = self.end(*to)?;
            let output = source.output(from.pin).ok_or(GraphError::InvalidPin)?.ty;
            let input = target.input(to.pin).ok_or(GraphError::InvalidPin)?.ty;
            if from.node == to.node {
                return Err(GraphError::SelfConnection);
            }
            let ty = if stored {
                self.nominals.carried(output, input)?
            } else {
                self.nominals.offered(output, input)?
            };
            if ty == ValueType::Unknown {
                return Err(GraphError::Unresolved);
            }
            let (slot, far) = Slot::of(from, to, ty);
            if added.iter().any(|(taken, _)| *taken == slot) {
                return Err(GraphError::Contended);
            }
            added.push((slot, far));
        }
        Ok(added)
    }

    /// Kahn's ordering over the data connections the rewrite leaves behind.
    fn admit_acyclic(
        &self,
        added: &[(Slot, Endpoint)],
        replaced: &impl Fn(Slot) -> bool,
    ) -> Result<(), GraphError> {
        let data = |(slot, far): &(Slot, Endpoint)| {
            (slot.side == Side::Input).then_some((far.node.0, slot.node.0))
        };
        if !added.iter().any(|entry| data(entry).is_some()) {
            return Ok(());
        }
        let mut edges: Vec<(usize, usize)> = added.iter().filter_map(data).collect();
        for (slot, link) in self.session.graph.owned() {
            let kept = !(replaced(slot)
                || self.gone(link.from.node)
                || self.gone(link.to.node)
                || self.rewrite.disconnect.contains(&(link.from, link.to)));
            if kept && slot.side == Side::Input {
                edges.push((link.from.node.0, link.to.node.0));
            }
        }
        edges.sort_unstable();
        let mut pending = Vec::new();
        let count = self.start + self.rewrite.insert.len();
        pending
            .try_reserve_exact(count)
            .map_err(|_| GraphError::Capacity)?;
        pending.resize(count, 0_usize);
        for (_, target) in &edges {
            *pending.get_mut(*target).ok_or(GraphError::MissingNode)? += 1;
        }
        let mut ready: Vec<usize> = (0..count)
            .filter(|node| pending.get(*node) == Some(&0))
            .collect();
        let mut settled = 0;
        while let Some(source) = ready.pop() {
            settled += 1;
            let first = edges.partition_point(|(from, _)| *from < source);
            let leaving = edges.iter().skip(first);
            for (_, target) in leaving.take_while(|(from, _)| *from == source) {
                let degree = pending.get_mut(*target).ok_or(GraphError::MissingNode)?;
                *degree = degree.saturating_sub(1);
                if *degree == 0 {
                    ready.push(*target);
                }
            }
        }
        if settled == count {
            Ok(())
        } else {
            Err(GraphError::DataCycle)
        }
    }
}
