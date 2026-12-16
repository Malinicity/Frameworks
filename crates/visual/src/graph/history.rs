use super::node::Incoming;
use super::{Endpoint, Graph, GraphError, Node, NodeId, Position, Properties, Revision};

#[derive(Debug)]
pub(super) struct SlotChange {
    pub endpoint: Endpoint,
    pub alternate: Option<Incoming>,
}

#[derive(Debug)]
pub(super) enum Change {
    Presence {
        id: NodeId,
        alternate: Option<Node>,
        outgoing: Vec<SlotChange>,
    },
    Move {
        id: NodeId,
        alternate: Position,
    },
    Rename {
        id: NodeId,
        alternate: Option<Box<str>>,
    },
    Properties { id: NodeId, alternate: Properties },
    Disconnect(Vec<SlotChange>),
    Links {
        primary: SlotChange,
        displaced: Option<SlotChange>,
    },
}

impl Change {
    pub fn toggle(&mut self, graph: &mut Graph, revision: Revision) -> Result<(), GraphError> {
        match self {
            Self::Presence {
                id,
                alternate,
                outgoing,
            } => {
                // Outgoing links only refer to other nodes. Preflight every slot
                // before swapping presence or links.
                for change in outgoing.iter() {
                    graph.incoming(change.endpoint)?;
                }
                let stored = graph.nodes.get_mut(id.0).ok_or(GraphError::MissingNode)?;
                std::mem::swap(stored, alternate);
                for change in outgoing {
                    graph.swap_incoming(change.endpoint, &mut change.alternate)?;
                }
            }
            Self::Move { id, alternate } => {
                std::mem::swap(&mut graph.node_mut(*id)?.position, alternate);
            }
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
            Self::Disconnect(slots) => {
                for change in slots.iter() {
                    graph.incoming(change.endpoint)?;
                }
                for change in slots {
                    graph.swap_incoming(change.endpoint, &mut change.alternate)?;
                }
            }
            Self::Links { primary, displaced } => {
                graph.incoming(primary.endpoint)?;
                if let Some(change) = displaced.as_ref() {
                    graph.incoming(change.endpoint)?;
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
