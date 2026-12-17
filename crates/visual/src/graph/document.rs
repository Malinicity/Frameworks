use super::slots::{Held, Slot};
use super::{
    CommentFrame, EdgeId, Endpoint, FrameId, GraphError, Node, NodeId, Nominals, ValueType,
};
use std::sync::Arc;

/// Connections one graph holds at most. Editing, reading and writing share it.
pub const MAX_EDGES: usize = 32_768;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Link {
    pub id: EdgeId,
    pub from: Endpoint,
    pub to: Endpoint,
}

#[derive(Debug, Default, Eq, PartialEq)]
pub struct Graph {
    pub(super) nominals: Arc<Nominals>,
    pub(super) nodes: Vec<Option<Node>>,
    pub(super) frames: Vec<Option<CommentFrame>>,
    /// Connections held by the nodes present, maintained by every exchange.
    links: usize,
}

impl Graph {
    /// How many connections the graph holds, without walking it.
    pub const fn link_count(&self) -> usize {
        self.links
    }

    /// Exchange what one identity slot holds, with the connections that
    /// arrive at it.
    pub(super) fn swap_node(
        &mut self,
        id: NodeId,
        other: &mut Option<Node>,
    ) -> Result<(), GraphError> {
        let stored = self.nodes.get_mut(id.0).ok_or(GraphError::MissingNode)?;
        let held = |node: &Option<Node>| node.as_ref().map_or(0, |node| node.slots.len());
        let (leaving, arriving) = (held(stored), held(other));
        std::mem::swap(stored, other);
        self.links = self.links - leaving + arriving;
        Ok(())
    }

    pub fn frames(&self) -> impl DoubleEndedIterator<Item = &CommentFrame> {
        self.frames.iter().filter_map(Option::as_ref)
    }

    pub fn frame(&self, id: FrameId) -> Option<&CommentFrame> {
        self.frames.get(id.0).and_then(Option::as_ref)
    }

    pub fn frame_members(&self, id: FrameId) -> impl Iterator<Item = &Node> {
        self.frame(id)
            .into_iter()
            .flat_map(move |frame| frame.members.iter().filter_map(move |id| self.node(*id)))
    }

    pub(super) fn frame_mut(&mut self, id: FrameId) -> Result<&mut CommentFrame, GraphError> {
        self.frames
            .get_mut(id.0)
            .and_then(Option::as_mut)
            .ok_or(GraphError::MissingFrame)
    }

    pub fn nodes(&self) -> impl DoubleEndedIterator<Item = &Node> {
        self.nodes.iter().filter_map(Option::as_ref)
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id.0).and_then(Option::as_ref)
    }

    pub(super) fn node_mut(&mut self, id: NodeId) -> Result<&mut Node, GraphError> {
        self.nodes
            .get_mut(id.0)
            .and_then(Option::as_mut)
            .ok_or(GraphError::MissingNode)
    }

    /// Every connection exactly once: in node order, and for each node the
    /// data arriving at its inputs and then the execution leaving its outputs.
    pub fn edges(&self) -> impl Iterator<Item = Link> + '_ {
        self.owned().map(|(_, link)| link)
    }

    /// Every connection with the slot that keeps it.
    pub(super) fn owned(&self) -> impl Iterator<Item = (Slot, Link)> + '_ {
        self.nodes().flat_map(|node| {
            let id = node.id();
            let held = move |slot: Slot| {
                let held = node.slots.get(slot.side, slot.pin)?;
                Some((slot, slot.link(held)))
            };
            let at = move |pin| Endpoint { node: id, pin };
            let inputs = node.inputs().iter();
            let outputs = node.outputs().iter();
            inputs
                .filter_map(move |spec| held(Slot::input(at(spec.pin))))
                .chain(outputs.filter_map(move |spec| held(Slot::output(at(spec.pin)))))
        })
    }

    /// The outputs connected to `input`: at most one for data, any number for
    /// execution.
    pub fn sources(&self, input: Endpoint) -> impl Iterator<Item = Endpoint> + '_ {
        let edges = self.edges().filter(move |link| link.to == input);
        edges.map(|link| link.from)
    }

    /// Whether anything is connected to `input`.
    pub fn is_fed(&self, input: Endpoint) -> bool {
        let data = self
            .node(input.node)
            .and_then(|node| node.incoming_from(input.pin));
        data.is_some() || self.sources(input).next().is_some()
    }

    /// The slot keeping the connection from `from` to `to`, if there is one.
    pub(super) fn slot_between(&self, from: Endpoint, to: Endpoint) -> Option<Slot> {
        let keeps = |slot: Slot, far: Endpoint| {
            self.held(slot)
                .is_some_and(|held| held.far == far)
                .then_some(slot)
        };
        keeps(Slot::input(to), from).or_else(|| keeps(Slot::output(from), to))
    }

    pub(super) fn held(&self, slot: Slot) -> Option<Held> {
        self.node(slot.node)?.slots.get(slot.side, slot.pin)
    }

    /// The type a new connection from `from` to `to` would carry. Nothing new
    /// is connected to or from a node whose declaration is missing.
    pub fn connection_type(&self, from: Endpoint, to: Endpoint) -> Result<ValueType, GraphError> {
        let missing = |id: NodeId| self.node(id).is_some_and(Node::is_missing);
        match self.stored_type(from, to) {
            Err(
                error @ (GraphError::MissingNode
                | GraphError::InvalidPin
                | GraphError::SelfConnection),
            ) => Err(error),
            _ if missing(from.node) || missing(to.node) => Err(GraphError::Unresolved),
            Ok(_) => {
                let (output, input) = self.pin_types(from, to)?;
                self.nominals.offered(output, input)
            }
            other => other,
        }
    }

    /// The type a connection already stored in a document carries. It admits
    /// what [`Graph::connection_type`] admits, and also keeps the connections
    /// of a node whose declaration is missing.
    pub fn stored_type(&self, from: Endpoint, to: Endpoint) -> Result<ValueType, GraphError> {
        let (output, input) = self.pin_types(from, to)?;
        if from.node == to.node {
            return Err(GraphError::SelfConnection);
        }
        self.nominals.carried(output, input)
    }

    fn pin_types(
        &self,
        from: Endpoint,
        to: Endpoint,
    ) -> Result<(ValueType, ValueType), GraphError> {
        let source = self.node(from.node).ok_or(GraphError::MissingNode)?;
        let target = self.node(to.node).ok_or(GraphError::MissingNode)?;
        let output = source.output_type(from.pin).ok_or(GraphError::InvalidPin)?;
        let input = target.input_type(to.pin).ok_or(GraphError::InvalidPin)?;
        Ok((output, input))
    }

    /// Exchange what a slot holds. Admission happens when an edit is prepared;
    /// history replays it regardless of the current contract.
    pub(super) fn swap_slot(
        &mut self,
        slot: Slot,
        other: &mut Option<Held>,
    ) -> Result<(), GraphError> {
        let arriving = usize::from(other.is_some());
        let node = self.node_mut(slot.node)?;
        node.slots.swap(slot.side, slot.pin, other);
        let leaving = usize::from(other.is_some());
        self.links = self.links - leaving + arriving;
        Ok(())
    }
}
