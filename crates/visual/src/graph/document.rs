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

    pub fn edges(&self) -> impl Iterator<Item = Link> + '_ {
        self.nodes().flat_map(|node| {
            node.kind()
                .inputs()
                .iter()
                .zip(node.incoming.iter())
                .filter_map(move |((pin, _), incoming)| {
                    incoming.map(|link| Link {
                        id: link.id,
                        from: link.source,
                        to: Endpoint {
                            node: node.id(),
                            pin: *pin,
                        },
                    })
                })
        })
    }

    pub fn connection_type(&self, from: Endpoint, to: Endpoint) -> Result<ValueType, GraphError> {
        let source = self.node(from.node).ok_or(GraphError::MissingNode)?;
        let target = self.node(to.node).ok_or(GraphError::MissingNode)?;
        let output = source
            .kind()
            .output_type(from.pin)
            .ok_or(GraphError::InvalidPin)?;
        let input = target
            .kind()
            .input_type(to.pin)
            .ok_or(GraphError::InvalidPin)?;
        if from.node == to.node {
            return Err(GraphError::SelfConnection);
        }
        if output != input {
            return Err(GraphError::IncompatibleType);
        }
        Ok(output)
    }

    pub(super) fn incoming(&self, endpoint: Endpoint) -> Result<Option<Incoming>, GraphError> {
        let node = self.node(endpoint.node).ok_or(GraphError::MissingNode)?;
        let slot = node.slot(endpoint.pin).ok_or(GraphError::InvalidPin)?;
        node.incoming
            .get(slot)
            .copied()
            .ok_or(GraphError::InvalidPin)
    }

    pub(super) fn swap_incoming(
        &mut self,
        endpoint: Endpoint,
        other: &mut Option<Incoming>,
    ) -> Result<(), GraphError> {
        let node = self.node_mut(endpoint.node)?;
        let slot = node.slot(endpoint.pin).ok_or(GraphError::InvalidPin)?;
        let stored = node.incoming.get_mut(slot).ok_or(GraphError::InvalidPin)?;
        std::mem::swap(stored, other);
        Ok(())
    }
}
