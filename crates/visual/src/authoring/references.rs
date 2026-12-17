//! Where a declaration is used, found by identity across the whole document.

use super::Authoring;
use crate::document::GraphId;
use crate::graph::{Kind, NodeId, SymbolId};
use crate::semantic::Scope;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    Declaration,
    Read,
    Write,
    Call,
    Entry,
    Return,
}

impl Role {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Declaration => "Declaration",
            Self::Read => "Read",
            Self::Write => "Write",
            Self::Call => "Call",
            Self::Entry => "Entry",
            Self::Return => "Return",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Reference {
    pub role: Role,
    /// The graph to show for this reference. A member variable is declared in
    /// no particular graph.
    pub graph: Option<GraphId>,
    pub node: Option<NodeId>,
}

impl Authoring {
    /// The declaration of `symbol` followed by every node that refers to it,
    /// in graph order and then node order. Empty if nothing is declared as it.
    pub fn references(&self, symbol: SymbolId) -> Vec<Reference> {
        let declared_in = if let Some(function) = self.symbols.function(symbol) {
            Some(function.graph)
        } else if let Some(variable) = self.symbols.variable(symbol) {
            match variable.scope {
                Scope::Member => None,
                Scope::Local(owner) => self.symbols.function(owner).map(|owner| owner.graph),
            }
        } else {
            return Vec::new();
        };
        let mut found = Vec::from([Reference {
            role: Role::Declaration,
            graph: declared_in,
            node: None,
        }]);
        for (graph, _) in self.graphs() {
            let Some(session) = self.session(graph) else {
                continue;
            };
            for node in session.graph().nodes() {
                let kind = node.kind();
                if kind.symbol() != Some(symbol) {
                    continue;
                }
                let role = match kind {
                    Kind::Get(_) => Role::Read,
                    Kind::Set(_) => Role::Write,
                    Kind::Call(_) => Role::Call,
                    Kind::Entry(_) => Role::Entry,
                    Kind::Return(_) => Role::Return,
                    _ => continue,
                };
                found.push(Reference {
                    role,
                    graph: Some(graph),
                    node: Some(node.id()),
                });
            }
        }
        found
    }
}
