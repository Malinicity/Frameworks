//! What a line of output, or a stop of the game, points at: a node or a
//! declaration of one document, which may not be the one in front.

use super::Msg;
use crate::graph::CameraAction;
use crate::studio::declare::Act;
use crate::studio::{Message, Studio};
use compiler::Origin;
use iced::Task;
use std::path::Path;
use visual::document::GraphId;
use visual::graph::{NodeId, Position, SymbolId};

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
    Graph {
        document: u128,
        graph: GraphId,
        /// The place of it to show.
        at: Option<Position>,
    },
}

pub(in crate::studio) fn target_of(origin: &Origin) -> Option<Target> {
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

    /// A graph, or a node of it.
    pub(in crate::studio) fn graph(document: u128, graph: GraphId, node: Option<NodeId>) -> Self {
        match node {
            Some(node) => Self::Node {
                document,
                graph,
                node,
            },
            None => Self::Graph {
                document,
                graph,
                at: None,
            },
        }
    }

    const fn document(self) -> u128 {
        match self {
            Self::Node { document, .. }
            | Self::Declaration { document, .. }
            | Self::Graph { document, .. } => document,
        }
    }
}

impl Studio {
    /// What was asked to be shown of a document that is open now.
    pub(in crate::studio) fn awaited(&mut self) -> Task<Message> {
        match self.build.awaited.take() {
            Some(target) => self.goto(target),
            None => Task::none(),
        }
    }

    /// Bring the document the target belongs to forward, whichever one it is,
    /// and show the node or the declaration there. A target is only ever
    /// understood by the document it names.
    pub(in crate::studio) fn goto(&mut self, target: Target) -> Task<Message> {
        let key = self
            .workspace
            .documents()
            .iter()
            .find(|held| held.id().number() == target.document())
            .map(crate::studio::workspace::Document::key);
        let Some(key) = key else {
            let product = self.build.product.as_ref();
            let built = product.into_iter().flat_map(|held| held.source.closed());
            let mut held = self.build.closed.iter().chain(built);
            let held = held.find(|held| held.document == target.document());
            let shelved = || self.shelved(target.document()).map(Path::to_path_buf);
            let Some(path) = held.map(|held| held.path.clone()).or_else(shelved) else {
                self.status = "That document is not open";
                return Task::none();
            };
            self.build.awaited = Some(target);
            return self.open_path(&path);
        };
        self.workspace.activate(key);
        match target {
            Target::Node { graph, node, .. } => {
                self.update(Message::Declare(Act::Goto(graph, Some(node))))
            }
            Target::Graph { graph, at, .. } => {
                let opened = self.update(Message::Declare(Act::Goto(graph, None)));
                let action = at.map(CameraAction::Center);
                let shown = action.map(|action| self.update(Message::Camera(action)));
                Task::batch([opened].into_iter().chain(shown))
            }
            Target::Declaration { symbol, .. } => {
                self.update(Message::Declare(Act::Select(symbol)))
            }
        }
    }
}
