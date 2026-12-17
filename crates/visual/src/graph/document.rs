use super::node::Incoming;
use super::{CommentFrame, EdgeId, Endpoint, FrameId, GraphError, Node, NodeId, ValueType};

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
}

impl Graph {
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

    /// The type a connection from `from` to `to` would carry. This is the one
    /// compatibility rule: types match exactly, and conversions are nodes.
    pub fn connection_type(&self, from: Endpoint, to: Endpoint) -> Result<ValueType, GraphError> {
        let source = self.node(from.node).ok_or(GraphError::MissingNode)?;
        let target = self.node(to.node).ok_or(GraphError::MissingNode)?;
        let output = source.output_type(from.pin).ok_or(GraphError::InvalidPin)?;
        let input = target.input_type(to.pin).ok_or(GraphError::InvalidPin)?;
        if from.node == to.node {
            return Err(GraphError::SelfConnection);
        }
        match (output, input) {
            _ if output == input => Ok(output),
            (ValueType::Integer, ValueType::Float) => Err(GraphError::NeedsConversion),
            _ => Err(GraphError::IncompatibleType),
        }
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
        let node = self.node_mut(endpoint.node)?;
        node.incoming.swap(endpoint.pin, other);
        Ok(())
    }
}
