//! What a line of output, or a stop of the game, points at: a node or a
//! declaration of one document, which may not be the one in front.

use super::Msg;
use crate::studio::declare::Act;
use crate::studio::{Message, Studio};
use compiler::Origin;
use iced::Task;
use visual::document::GraphId;
use visual::graph::{NodeId, SymbolId};

/// Where a line of output leads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    /// A node, in the document that has the number `document`.
    Node {
        document: u128,
        graph: GraphId,
        node: NodeId,
    },
    Declaration {
        document: u128,
        symbol: SymbolId,
    },
}

pub(super) fn target_of(origin: &Origin) -> Option<Target> {
    match origin {
        Origin::Node {
            document,
            graph,
            node,
            ..
        } => Some(Target::Node {
            document: *document,
            graph: *graph,
            node: *node,
        }),
        Origin::Declaration { document, symbol } => Some(Target::Declaration {
            document: *document,
            symbol: *symbol,
        }),
        Origin::Glue { .. } => None,
    }
}

impl Target {
    pub(in crate::studio) const fn message(self) -> Message {
        Message::Build(Msg::Goto(self))
    }

    const fn document(self) -> u128 {
        match self {
            Self::Node { document, .. } | Self::Declaration { document, .. } => document,
        }
    }
}

impl Studio {
    /// Bring the document the target belongs to forward, whichever one it is,
    /// and show the node or the declaration there. A target is only ever
    /// understood by the document it names.
    pub(super) fn goto(&mut self, target: Target) -> Task<Message> {
        let key = self
            .workspace
            .documents()
            .iter()
            .find(|held| held.id().number() == target.document())
            .map(crate::studio::workspace::Document::key);
        let Some(key) = key else {
            self.status = "That document is not open";
            return Task::none();
        };
        self.workspace.activate(key);
        match target {
            Target::Node { graph, node, .. } => {
                Task::done(Message::Declare(Act::Goto(graph, Some(node))))
            }
            Target::Declaration { symbol, .. } => Task::done(Message::Declare(Act::Select(symbol))),
        }
    }
}
