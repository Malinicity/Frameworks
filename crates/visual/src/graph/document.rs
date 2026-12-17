use super::node::Incoming;
use super::{CommentFrame, EdgeId, Endpoint, FrameId, GraphError, Node, NodeId, ValueType};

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
        let held = |node: &Option<Node>| node.as_ref().map_or(0, |node| node.incoming.len());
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

    /// Every connection, in node order and then in the order of the target's inputs.
    pub fn edges(&self) -> impl Iterator<Item = Link> + '_ {
        self.nodes().flat_map(|node| {
            node.inputs().iter().filter_map(move |spec| {
                node.incoming.get(spec.pin).map(|link| Link {
                    id: link.id,
                    from: link.source,
                    to: Endpoint {
                        node: node.id(),
                        pin: spec.pin,
                    },
                })
            })
        })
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
            other => other,
        }
    }

    /// The type a connection already stored in a document carries. It admits
    /// what [`Graph::connection_type`] admits, and also keeps the connections
    /// of a node whose declaration is missing.
    pub fn stored_type(&self, from: Endpoint, to: Endpoint) -> Result<ValueType, GraphError> {
        let source = self.node(from.node).ok_or(GraphError::MissingNode)?;
        let target = self.node(to.node).ok_or(GraphError::MissingNode)?;
        let output = source.output_type(from.pin).ok_or(GraphError::InvalidPin)?;
        let input = target.input_type(to.pin).ok_or(GraphError::InvalidPin)?;
        if from.node == to.node {
            return Err(GraphError::SelfConnection);
        }
        carried(output, input)
    }

    pub(super) fn incoming(&self, endpoint: Endpoint) -> Result<Option<Incoming>, GraphError> {
        let node = self.node(endpoint.node).ok_or(GraphError::MissingNode)?;
        node.input_type(endpoint.pin)
            .ok_or(GraphError::InvalidPin)?;
        Ok(node.incoming.get(endpoint.pin))
    }

    /// Exchange what arrives at an input. Admission of the pin happens when an
    /// edit is prepared; history replays it regardless of the current contract.
    pub(super) fn swap_incoming(
        &mut self,
        endpoint: Endpoint,
        other: &mut Option<Incoming>,
    ) -> Result<(), GraphError> {
        let arriving = usize::from(other.is_some());
        let node = self.node_mut(endpoint.node)?;
        node.incoming.swap(endpoint.pin, other);
        let leaving = usize::from(other.is_some());
        self.links = self.links - leaving + arriving;
        Ok(())
    }
}

/// The one compatibility rule: types match exactly, and conversions are nodes.
/// A data pin of unknown type gives no evidence against another data pin.
pub(super) fn carried(output: ValueType, input: ValueType) -> Result<ValueType, GraphError> {
    let execution = output == ValueType::Execution || input == ValueType::Execution;
    match (output, input) {
        (ValueType::Unknown, _) | (_, ValueType::Unknown) if !execution => Ok(ValueType::Unknown),
        _ if output == input => Ok(output),
        (ValueType::INTEGER, ValueType::FLOAT) => Err(GraphError::NeedsConversion),
        _ => Err(GraphError::IncompatibleType),
    }
}
