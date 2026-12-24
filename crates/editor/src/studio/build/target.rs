//! What a line of output, or a stop of the game, points at: a node or a
//! declaration of one document, which may not be the one in front.

use super::{Level, Line, Msg, part_named};
use crate::graph::{CameraAction, Flag};
use crate::studio::declare::Act;
use crate::studio::{Message, Studio};
use compiler::Origin;
use iced::Task;
use std::path::Path;
use visual::document::{DocumentId, GraphId};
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
    /// A beat of a dialogue, by its place when the line was said.
    Beat {
        document: u128,
        symbol: SymbolId,
        beat: u32,
    },
    /// A state of a state tree, by its place when the line was said.
    State {
        document: u128,
        symbol: SymbolId,
        state: u32,
    },
    /// A state, transition or parameter of a state machine of animations, by
    /// its identity; zero for the machine itself.
    Machine {
        document: u128,
        symbol: SymbolId,
        part: u32,
    },
    /// A rule or a task of a state tree, or a test of a query.
    Part {
        document: u128,
        symbol: SymbolId,
        part: compiler::Part,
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
        Origin::State {
            document,
            symbol,
            state,
            ..
        } => Some(Target::State {
            document: *document,
            symbol: *symbol,
            state: u32::from(*state),
        }),
        Origin::Part {
            document,
            symbol,
            part,
        } => Some(Target::Part {
            document: *document,
            symbol: *symbol,
            part: *part,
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

    /// The same, at beat `beat` when it leads to a dialogue.
    pub(super) const fn at_beat(self, beat: u32) -> Self {
        match self {
            Self::Declaration { document, symbol } => Self::Beat {
                document,
                symbol,
                beat,
            },
            other => other,
        }
    }

    /// The same, at state `state` when it leads to a state tree.
    pub(super) const fn at_state(self, state: u32) -> Self {
        match self {
            Self::Declaration { document, symbol } => Self::State {
                document,
                symbol,
                state,
            },
            other => other,
        }
    }

    /// The same, at the part `part` when it leads to a state machine.
    pub(super) const fn at_part(self, part: u32) -> Self {
        match self {
            Self::Declaration { document, symbol } => Self::Machine {
                document,
                symbol,
                part,
            },
            other => other,
        }
    }

    /// The node or the declaration it leads to, as the compiler names it.
    pub(super) fn origin(self) -> Option<Origin> {
        match self {
            Self::Node {
                document,
                graph,
                node,
            } => Some(Origin::node(DocumentId::new(document), graph, node, &[])),
            Self::Declaration { document, symbol }
            | Self::Beat {
                document, symbol, ..
            }
            | Self::State {
                document, symbol, ..
            }
            | Self::Machine {
                document, symbol, ..
            } => Some(Origin::declaration(DocumentId::new(document), symbol)),
            Self::Part {
                document,
                symbol,
                part,
            } => Some(Origin::Part {
                document,
                symbol,
                part,
            }),
            Self::Graph { .. } => None,
        }
    }

    pub(in crate::studio) const fn document(self) -> u128 {
        match self {
            Self::Node { document, .. }
            | Self::Declaration { document, .. }
            | Self::Beat { document, .. }
            | Self::State { document, .. }
            | Self::Machine { document, .. }
            | Self::Part { document, .. }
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
            Target::Beat { symbol, beat, .. } => {
                let shown = self.update(Message::Declare(Act::Select(symbol)));
                Task::batch([shown, self.show_beat(beat)])
            }
            Target::State { symbol, state, .. } => {
                let shown = self.update(Message::Declare(Act::Select(symbol)));
                self.show_state(state);
                shown
            }
            Target::Machine { symbol, part, .. } => {
                let shown = self.update(Message::Declare(Act::Select(symbol)));
                self.show_part(part);
                shown
            }
            Target::Part { symbol, part, .. } => {
                let shown = self.update(Message::Declare(Act::Select(symbol)));
                let held = self.workspace.document();
                let found = held.and_then(|held| part_named(held.authoring(), symbol, part));
                let state = found.and_then(|(state, _)| u32::try_from(state?).ok());
                if let Some(state) = state {
                    self.show_state(state);
                }
                shown
            }
        }
    }
}

const EDITED: &str = "Changed since the running game was built";

/// What marks the nodes of one graph: for each that the output says something
/// about, all it says, the worst first. Read from the output each time it is
/// shown, so there is nothing of its own to keep in step.
pub(super) fn flags(lines: &[Line], document: u128, graph: GraphId) -> Vec<Flag<'_>> {
    let here = lines.iter().filter_map(|line| match line.target {
        Some(Target::Node {
            document: held,
            graph: of,
            node,
        }) if held == document && of == graph => Some((node, line)),
        _ => None,
    });
    let mut found: Vec<(NodeId, &Line)> = here.collect();
    found.sort_by_key(|&(node, line)| (node, weight(line.level)));
    let runs = found.chunk_by(|a, b| a.0 == b.0);
    runs.filter_map(|run| {
        let &(node, worst) = run.first()?;
        Some(Flag {
            node,
            level: worst.level,
            said: run.iter().map(|(_, line)| line.text.as_str()).collect(),
        })
    })
    .collect()
}

const fn weight(level: Level) -> u8 {
    match level {
        Level::Error => 0,
        Level::Warning => 1,
        Level::Note => 2,
        Level::Help => 3,
    }
}

impl Studio {
    /// [`flags`] of the graph in front.
    pub(in crate::studio) fn flags(&self) -> Vec<Flag<'_>> {
        let graph = self.workspace.active.graph();
        let Some(document) = self.authoring().map(|held| held.id().number()) else {
            return Vec::new();
        };
        let mut found = flags(&self.build.lines, document, graph);
        // Each node edited since the running game was built says so.
        for node in self.session().graph().nodes() {
            let node = node.id();
            if !self.run.edited(Target::graph(document, graph, Some(node))) {
                continue;
            }
            match found.iter_mut().find(|flag| flag.node == node) {
                Some(flag) => flag.said.push(EDITED),
                None => found.push(Flag {
                    node,
                    level: Level::Note,
                    said: vec![EDITED],
                }),
            }
        }
        found
    }
}
