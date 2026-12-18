//! Uses of macros and collapsed graphs while a function is lowered.
//!
//! A body is expanded once per use, so each use is a frame of its own: its
//! nodes are the same nodes as every other use of the body, and only the
//! frame tells them apart. The frame also remembers the chain of uses, which
//! is the origin every statement of the body carries.

use crate::origin::Use;
use crate::refusal::Refusal;
use visual::document::GraphId;
use visual::graph::NodeId;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct FrameId(usize);

#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    pub graph: GraphId,
    /// The frame that holds the use, and the node that is the use.
    pub parent: Option<(FrameId, NodeId)>,
}

#[derive(Debug)]
pub(super) struct Frames {
    items: Vec<Frame>,
}

impl Frames {
    pub fn new(graph: GraphId) -> Self {
        Self {
            items: vec![Frame {
                graph,
                parent: None,
            }],
        }
    }

    pub const ROOT: FrameId = FrameId(0);

    pub fn get(&self, id: FrameId) -> Result<Frame, Refusal> {
        let found = self.items.get(id.0).copied();
        found.ok_or(Refusal::internal("frame does not exist"))
    }

    /// The frame of the body `graph` as used by `node` of `parent`.
    pub fn child(&mut self, parent: FrameId, node: NodeId, graph: GraphId) -> FrameId {
        let existing = self
            .items
            .iter()
            .position(|frame| frame.parent == Some((parent, node)));
        let index = match existing {
            Some(index) => index,
            None => {
                self.items.push(Frame {
                    graph,
                    parent: Some((parent, node)),
                });
                self.items.len() - 1
            }
        };
        FrameId(index)
    }

    /// The uses that lead to `id`, outermost first.
    pub fn through(&self, id: FrameId) -> Result<Vec<Use>, Refusal> {
        let mut chain = Vec::new();
        let mut current = self.get(id)?;
        while let Some((parent, node)) = current.parent {
            let outer = self.get(parent)?;
            chain.push(Use {
                graph: outer.graph,
                node,
            });
            current = outer;
        }
        chain.reverse();
        Ok(chain)
    }
}
