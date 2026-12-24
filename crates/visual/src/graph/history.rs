use super::slots::{Held, Slot};
use super::{
    CommentFrame, FrameId, FrameRect, Given, Graph, GraphError, Literal, Node, NodeId, Position,
    Properties, Revision, Trigger,
};

#[derive(Debug)]
pub(super) struct SlotChange {
    pub slot: Slot,
    pub alternate: Option<Held>,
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
        node: Box<(NodeId, Option<Node>)>,
        outgoing: Vec<SlotChange>,
    },
    GroupPresence {
        nodes: Vec<(NodeId, Option<Node>)>,
        outgoing: Vec<SlotChange>,
        /// Values of surviving nodes that change with the group.
        literals: Vec<(NodeId, Option<Box<Literal>>)>,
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
    Trigger {
        id: NodeId,
        alternate: Option<Box<Trigger>>,
    },
    Literal {
        id: NodeId,
        alternate: Option<Box<Literal>>,
    },
    Given {
        id: NodeId,
        alternate: Given,
    },
    Disconnect(Vec<SlotChange>),
    Link(SlotChange),
    /// Several changes that are one step of history. `done` says which way
    /// they stand, because they are undone in reverse order.
    Batch {
        steps: Vec<Change>,
        done: bool,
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
                toggle_presence(graph, std::slice::from_mut(&mut **node), outgoing)?;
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
            Self::Trigger { id, alternate } => {
                let node = graph.node_mut(*id)?;
                std::mem::swap(&mut node.trigger, alternate);
                node.appearance = revision;
            }
            Self::Literal { id, alternate } => {
                let node = graph.node_mut(*id)?;
                std::mem::swap(&mut node.literal, alternate);
                node.appearance = revision;
            }
            Self::Given { id, alternate } => {
                let node = graph.node_mut(*id)?;
                std::mem::swap(&mut node.given, alternate);
                node.appearance = revision;
            }
            Self::Disconnect(slots) => {
                for change in slots.iter() {
                    graph
                        .node(change.slot.node)
                        .ok_or(GraphError::MissingNode)?;
                }
                for change in slots {
                    graph.swap_slot(change.slot, &mut change.alternate)?;
                }
            }
            Self::Link(change) => graph.swap_slot(change.slot, &mut change.alternate)?,
            Self::Batch { steps, done } => {
                if *done {
                    for step in steps.iter_mut().rev() {
                        step.toggle(graph, revision)?;
                    }
                } else {
                    for step in steps.iter_mut() {
                        step.toggle(graph, revision)?;
                    }
                }
                *done = !*done;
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
            .get(change.slot.node.0)
            .ok_or(GraphError::MissingNode)?;
    }
    for (id, alternate) in nodes {
        graph.swap_node(*id, alternate)?;
    }
    for change in outgoing {
        graph.swap_slot(change.slot, &mut change.alternate)?;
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
