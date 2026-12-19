//! The input actions of the engine project that a document names.

use super::Authoring;
use crate::document::GraphId;
use crate::graph::{Builtin, Kind, Literal, NodeId, Parts, Pin};
use crate::semantic::{Shape, Symbols};

/// The classes of the engine whose functions are asked about an action.
const ASKED: [&str; 2] = ["Input", "InputEvent"];

impl Symbols {
    /// Whether the input `pin` of a node of `kind` takes the name of an
    /// input action.
    pub fn takes_action(&self, kind: Kind, pin: Pin) -> bool {
        let (Kind::Call(id), Pin::Port(port)) = (kind, pin) else {
            return false;
        };
        let Some(([owner, _], Shape::Function { inputs, .. })) = self.shape(id) else {
            return false;
        };
        let mut ports = inputs.iter().map(|held| &held.port);
        let is_name = |ty| ty == crate::graph::DataType::Builtin(Builtin::StringName);
        ASKED.contains(&owner) && ports.any(|held| held.id == port && is_name(held.ty()))
    }
}

impl Authoring {
    /// Each constant that names an input action, with where it is.
    pub fn actions(&self) -> Vec<((GraphId, NodeId), &str)> {
        let sessions = self.graphs();
        let sessions = sessions.filter_map(|(id, _)| Some((id, self.session(id)?)));
        let found = sessions.flat_map(|(id, session)| {
            let graph = session.graph();
            graph.edges().filter_map(move |link| {
                let user = graph.node(link.to.node)?;
                let from = graph.node(link.from.node)?;
                let Literal::Builtin(Builtin::StringName, Parts::Text(name)) = from.literal()?
                else {
                    return None;
                };
                let takes = self.symbols.takes_action(user.kind(), link.to.pin);
                takes.then_some(((id, from.id()), &**name))
            })
        });
        found.collect()
    }

    /// Whether the constant at `node` names an input action.
    pub fn names_action(&self, graph: GraphId, node: NodeId) -> bool {
        self.actions().iter().any(|(at, _)| *at == (graph, node))
    }
}
