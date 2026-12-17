use super::node::Incoming;
use super::{
    CommentFrame, Endpoint, FrameId, FrameRect, Graph, GraphError, Literal, Node, NodeId, Position,
    Properties, Revision,
};

#[derive(Debug)]
pub(super) struct SlotChange {
    pub endpoint: Endpoint,
    pub alternate: Option<Incoming>,
}

#[derive(Debug)]
pub(super) enum Change {
    FramePresence {
        id: FrameId,
        alternate: Option<CommentFrame>,
    },
    FrameTitle {
        id: FrameId,
        alternate: Box<str>,
    },
    FrameMembers {
        id: FrameId,
        alternate: Vec<NodeId>,
    },
    FrameLayout {
        id: FrameId,
        alternate: FrameRect,
        moves: Vec<(NodeId, Position)>,
    },
    Presence {
        node: (NodeId, Option<Node>),
        outgoing: Vec<SlotChange>,
    },
    GroupPresence {
        nodes: Vec<(NodeId, Option<Node>)>,
        outgoing: Vec<SlotChange>,
        /// Values of surviving nodes that change with the group.
        literals: Vec<(NodeId, Option<Literal>)>,
    },
    Moves(Vec<(NodeId, Position)>),
    Move((NodeId, Position)),
    Rename {
        id: NodeId,
        alternate: Option<Box<str>>,
    },
    Properties {
        id: NodeId,
        alternate: Properties,
    },
    Literal {
        id: NodeId,
        alternate: Option<Literal>,
    },
    Disconnect(Vec<SlotChange>),
    Links {
        primary: SlotChange,
        displaced: Option<SlotChange>,
    },
}

impl Change {
    pub fn toggle(&mut self, graph: &mut Graph, revision: Revision) -> Result<(), GraphError> {
        match self {
            Self::FramePresence { id, alternate } => {
                let stored = graph.frames.get_mut(id.0).ok_or(GraphError::MissingFrame)?;
                std::mem::swap(stored, alternate);
            }
            Self::FrameTitle { id, alternate } => {
                let frame = graph.frame_mut(*id)?;
                std::mem::swap(&mut frame.title, alternate);
                frame.appearance = revision;
            }
            Self::FrameMembers { id, alternate } => {
                let frame = graph.frame_mut(*id)?;
                std::mem::swap(&mut frame.members, alternate);
                frame.appearance = revision;
            }
            Self::FrameLayout {
                id,
                alternate,
                moves,
            } => {
                graph.frame(*id).ok_or(GraphError::MissingFrame)?;
                toggle_moves(graph, moves)?;
                let frame = graph.frame_mut(*id)?;
                std::mem::swap(&mut frame.rect, alternate);
                frame.appearance = revision;
            }
            Self::Presence { node, outgoing } => {
                toggle_presence(graph, std::slice::from_mut(node), outgoing)?;
            }
            Self::GroupPresence {
                nodes,
                outgoing,
                literals,
            } => {
                for (id, _) in literals.iter() {
                    graph.node(*id).ok_or(GraphError::MissingNode)?;
                }
                toggle_presence(graph, nodes, outgoing)?;
                for (id, alternate) in literals {
                    let node = graph.node_mut(*id)?;
                    std::mem::swap(&mut node.literal, alternate);
                    node.appearance = revision;
                }
            }
            Self::Moves(moves) => toggle_moves(graph, moves)?,
            Self::Move(movement) => toggle_moves(graph, std::slice::from_mut(movement))?,
            Self::Rename { id, alternate } => {
                let node = graph.node_mut(*id)?;
                std::mem::swap(&mut node.title, alternate);
                node.appearance = revision;
            }
            Self::Properties { id, alternate } => {
                let node = graph.node_mut(*id)?;
                std::mem::swap(&mut node.properties, alternate);
                node.appearance = revision;
            }
            Self::Literal { id, alternate } => {
                let node = graph.node_mut(*id)?;
                std::mem::swap(&mut node.literal, alternate);
                node.appearance = revision;
            }
            Self::Disconnect(slots) => {
                for change in slots.iter() {
                    graph
                        .node(change.endpoint.node)
                        .ok_or(GraphError::MissingNode)?;
                }
                for change in slots {
                    graph.swap_incoming(change.endpoint, &mut change.alternate)?;
                }
            }
            Self::Links { primary, displaced } => {
                graph
                    .node(primary.endpoint.node)
                    .ok_or(GraphError::MissingNode)?;
                if let Some(change) = displaced.as_ref() {
                    graph
                        .node(change.endpoint.node)
                        .ok_or(GraphError::MissingNode)?;
                }
                graph.swap_incoming(primary.endpoint, &mut primary.alternate)?;
                if let Some(change) = displaced {
                    graph.swap_incoming(change.endpoint, &mut change.alternate)?;
                }
            }
        }
        Ok(())
    }
}

fn toggle_presence(
    graph: &mut Graph,
    nodes: &mut [(NodeId, Option<Node>)],
    outgoing: &mut [SlotChange],
) -> Result<(), GraphError> {
    // External links refer exclusively to nodes outside the presence delta.
    for (id, _) in nodes.iter() {
        graph.nodes.get(id.0).ok_or(GraphError::MissingNode)?;
    }
    for change in outgoing.iter() {
        graph
            .nodes
            .get(change.endpoint.node.0)
            .ok_or(GraphError::MissingNode)?;
    }
    for (id, alternate) in nodes {
        graph.swap_node(*id, alternate)?;
    }
    for change in outgoing {
        graph.swap_incoming(change.endpoint, &mut change.alternate)?;
    }
    Ok(())
}

fn toggle_moves(graph: &mut Graph, moves: &mut [(NodeId, Position)]) -> Result<(), GraphError> {
    for (id, _) in moves.iter() {
        graph.node(*id).ok_or(GraphError::MissingNode)?;
    }
    for (id, position) in moves {
        std::mem::swap(&mut graph.node_mut(*id)?.position, position);
    }
    Ok(())
}
