//! One edit made of several: a node placed or removed together with the
//! connections that change with it. Either all of it is recorded as a single
//! history entry or none of it happens.

use super::{Change, GraphError, Revision, Session};
use crate::graph::slots::Slot;
use crate::graph::{Endpoint, Graph, Link, NodeId, NodeTemplate, Pin, ValueType};

/// One end of a connection a compound edit makes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum End {
    /// A pin of a node that is already there.
    At(Endpoint),
    /// A pin of the node the edit places: the first that takes the other end,
    /// preferring one of exactly its type.
    Placed,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Rewire {
    pub remove: Option<NodeId>,
    pub unlink: Vec<(Endpoint, Endpoint)>,
    /// Connections to make, in order: producer first.
    pub link: Vec<(End, End)>,
}

impl Rewire {
    /// This edit, also moving every connection of the pin `from` to the pin
    /// `to`. `output` says which side both pins are on.
    pub fn moving(mut self, graph: &Graph, from: Endpoint, output: bool, to: Endpoint) -> Self {
        for link in graph.edges() {
            let (near, far) = if output {
                (link.from, link.to)
            } else {
                (link.to, link.from)
            };
            if near != from {
                continue;
            }
            self.unlink.push((link.from, link.to));
            self.link.push(if output {
                (End::At(to), End::At(far))
            } else {
                (End::At(far), End::At(to))
            });
        }
        self
    }
}

impl Graph {
    /// The connection that stops existing if `from` is connected to `to`: what
    /// feeds an occupied data input, or where an occupied execution output
    /// leads now.
    pub fn replaced_by(&self, from: Endpoint, to: Endpoint) -> Option<Link> {
        let ty = self.connection_type(from, to).ok()?;
        let (slot, far) = Slot::of(from, to, ty);
        let held = self.held(slot)?;
        if held.far == far {
            return None;
        }
        let mut edges = self.edges();
        edges.find(|link| link.id == held.id)
    }

    /// The edit that removes `id` and joins what led into it to what it led
    /// to, where that is unambiguous: one connection in, one connection out,
    /// of one type, and nothing else read from the node.
    pub fn bypass(&self, id: NodeId) -> Option<Rewire> {
        let node = self.node(id)?;
        let mut outgoing = self.edges().filter(|link| link.from.node == id);
        let (out, None) = (outgoing.next()?, outgoing.next()) else {
            return None;
        };
        let carried = node.output_type(out.from.pin)?;
        let branches = node.outputs().iter().filter(|spec| spec.ty == carried);
        if branches.count() != 1 {
            return None;
        }
        let mut incoming = self
            .edges()
            .filter(|link| link.to.node == id && node.input_type(link.to.pin) == Some(carried));
        let (into, None) = (incoming.next()?, incoming.next()) else {
            return None;
        };
        let passes = carried == ValueType::Execution
            || matches!(
                node.kind(),
                crate::graph::Kind::Reroute | crate::graph::Kind::Relay(_)
            );
        if !passes || self.connection_type(into.from, out.to) != Ok(carried) {
            return None;
        }
        Some(Rewire {
            remove: Some(id),
            unlink: Vec::new(),
            link: Vec::from([(End::At(into.from), End::At(out.to))]),
        })
    }
}

impl Session {
    /// Perform `rewire` as one edit. `template` is the node `End::Placed`
    /// refers to.
    pub fn rewire(
        &mut self,
        expected: Revision,
        template: Option<NodeTemplate>,
        rewire: &Rewire,
    ) -> Result<Option<NodeId>, GraphError> {
        let revision = self.admit_edit(expected)?;
        let slots = self.graph.nodes.len();
        let mut steps = Vec::new();
        let outcome = self.stage(revision, template, rewire, &mut steps);
        match outcome {
            Ok(placed) if !steps.is_empty() => {
                self.push(Change::Batch { steps, done: true }, revision)?;
                Ok(placed)
            }
            other => {
                for step in steps.iter_mut().rev() {
                    step.toggle(&mut self.graph, self.revision)?;
                }
                self.graph.nodes.truncate(slots);
                self.visited.truncate(slots);
                other.and(Err(GraphError::NoChange))
            }
        }
    }

    fn stage(
        &mut self,
        revision: Revision,
        template: Option<NodeTemplate>,
        rewire: &Rewire,
        steps: &mut Vec<Change>,
    ) -> Result<Option<NodeId>, GraphError> {
        let mut placed = None;
        if let Some(template) = template {
            let id = NodeId(self.graph.nodes.len());
            let position = template.position();
            let change = self.new_node(template, position)?;
            self.run(change, revision, steps)?;
            placed = Some(id);
        }
        for (from, to) in &rewire.unlink {
            let change = self.unlink(*from, *to)?;
            self.run(change, revision, steps)?;
        }
        if let Some(id) = rewire.remove {
            let change = self.delete(id)?;
            self.run(change, revision, steps)?;
        }
        for (from, to) in &rewire.link {
            let (from, to) = self.ends(*from, *to, placed)?;
            let change = self.connect(from, to)?;
            self.run(change, revision, steps)?;
        }
        Ok(placed)
    }

    fn run(
        &mut self,
        mut change: Change,
        revision: Revision,
        steps: &mut Vec<Change>,
    ) -> Result<(), GraphError> {
        change.toggle(&mut self.graph, revision)?;
        steps.push(change);
        Ok(())
    }

    fn ends(
        &self,
        from: End,
        to: End,
        placed: Option<NodeId>,
    ) -> Result<(Endpoint, Endpoint), GraphError> {
        match (from, to) {
            (End::At(from), End::At(to)) => Ok((from, to)),
            (End::At(from), End::Placed) => {
                let to = self.fitting(from, true, placed)?;
                Ok((from, to))
            }
            (End::Placed, End::At(to)) => {
                let from = self.fitting(to, false, placed)?;
                Ok((from, to))
            }
            (End::Placed, End::Placed) => Err(GraphError::SelfConnection),
        }
    }

    /// The pin of the placed node that connects to `other`, which is an
    /// output if `output`.
    fn fitting(
        &self,
        other: Endpoint,
        output: bool,
        placed: Option<NodeId>,
    ) -> Result<Endpoint, GraphError> {
        let id = placed.ok_or(GraphError::MissingNode)?;
        let node = self.graph.node(id).ok_or(GraphError::MissingNode)?;
        let far = self.graph.node(other.node).ok_or(GraphError::MissingNode)?;
        let wanted = if output {
            far.output_type(other.pin)
        } else {
            far.input_type(other.pin)
        };
        let wanted = wanted.ok_or(GraphError::InvalidPin)?;
        let pins = if output {
            node.inputs()
        } else {
            node.outputs()
        };
        let end = |pin: Pin| Endpoint { node: id, pin };
        let admits = |pin: Pin| {
            let (from, to) = if output {
                (other, end(pin))
            } else {
                (end(pin), other)
            };
            self.graph.connection_type(from, to).is_ok()
        };
        let exact = pins.iter().filter(|spec| spec.ty == wanted);
        let mut candidates = exact.chain(pins.iter()).map(|spec| spec.pin);
        let found = candidates.find(|pin| admits(*pin));
        found.map(end).ok_or(GraphError::IncompatibleType)
    }
}

impl crate::authoring::Authoring {
    /// Whether a node of `kind` placed in `graph` would have a pin that
    /// connects to `other`, which is an output if `output`.
    pub fn fits(
        &self,
        graph: crate::document::GraphId,
        kind: crate::graph::Kind,
        other: Endpoint,
        output: bool,
    ) -> bool {
        let Ok(template) = self.template(graph, kind, crate::graph::Position::new(0, 0)) else {
            return false;
        };
        let Some(held) = self.session(graph).map(Session::graph) else {
            return false;
        };
        let Some(far) = held.node(other.node) else {
            return false;
        };
        let contract = template.contract();
        if output {
            far.output_type(other.pin).is_some_and(|ty| {
                let mut pins = contract.inputs().iter();
                pins.any(|spec| held.nominals.offered(ty, spec.ty).is_ok())
            })
        } else {
            far.input_type(other.pin).is_some_and(|ty| {
                let mut pins = contract.outputs().iter();
                pins.any(|spec| held.nominals.offered(spec.ty, ty).is_ok())
            })
        }
    }
}
