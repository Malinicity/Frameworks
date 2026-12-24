//! Where a declaration is used, found by identity across the whole document.

use super::Authoring;
use crate::document::GraphId;
use crate::graph::{Kind, Literal, Node, NodeId, SymbolId};
use crate::semantic::{Origin, Scope, Symbols};

/// What a symbol of a document is for a whole project, by which its uses are
/// found in every document of it.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Referent {
    /// What a document declares, by its identity there.
    Declared(Origin),
    /// A class of the engine, or a member of one.
    Engine {
        class: String,
        member: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    Declaration,
    Read,
    Write,
    Call,
    Entry,
    Return,
    Construct,
    Destructure,
    Branch,
    Compare,
    Emit,
    Handle,
    Expansion,
    Tunnel,
    /// A node holding or operating on a value of the declared type.
    Value,
    /// Another declaration whose type mentions this one.
    Type,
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
            Self::Construct => "Make",
            Self::Destructure => "Break",
            Self::Branch => "Switch",
            Self::Compare => "Compare",
            Self::Emit => "Emit",
            Self::Handle => "Handler",
            Self::Expansion => "Use",
            Self::Tunnel => "Tunnels",
            Self::Value => "Value",
            Self::Type => "Used as a type",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Reference {
    pub role: Role,
    /// The graph to show for this reference. Most declarations are made in no
    /// particular graph.
    pub graph: Option<GraphId>,
    pub node: Option<NodeId>,
}

fn holds_case(value: &Literal, case: SymbolId) -> bool {
    match value {
        Literal::Case { case: held, .. } => *held == case,
        Literal::Record { fields, .. } => fields.iter().any(|(_, held)| holds_case(held, case)),
        Literal::List { items, .. } | Literal::Set { items, .. } => {
            items.iter().any(|held| holds_case(held, case))
        }
        Literal::Map { entries, .. } => entries
            .iter()
            .any(|(key, held)| holds_case(key, case) || holds_case(held, case)),
        _ => false,
    }
}

/// What `node` does with `symbol`, if it refers to it at all.
fn role_of(symbols: &Symbols, node: &Node, symbol: SymbolId) -> Option<Role> {
    let kind = node.kind();
    if node.values().any(|value| holds_case(value, symbol)) {
        return Some(Role::Value);
    }
    if let Kind::Switch(of) = kind {
        let owner = symbols.enumeration(of);
        if owner.is_some_and(|owner| owner.case(symbol).is_some()) {
            return Some(Role::Branch);
        }
    }
    let owns_field = |field: SymbolId| {
        let found = symbols.field(field);
        found.is_some_and(|(owner, _)| owner.id == symbol)
    };
    let mentioned = kind.mentions().any(|id| id == symbol);
    match kind {
        Kind::Field(field) if mentioned || owns_field(field) => Some(Role::Read),
        Kind::With(field) if mentioned || owns_field(field) => Some(Role::Write),
        _ if !mentioned => None,
        Kind::Get(_) => Some(Role::Read),
        Kind::Set(_) => Some(Role::Write),
        Kind::Call(_) | Kind::Parent(_) | Kind::Send(..) | Kind::Gather(..) => Some(Role::Call),
        Kind::Reference(_) => Some(Role::Handle),
        Kind::Entry(_) => Some(Role::Entry),
        Kind::Return(_) => Some(Role::Return),
        Kind::Make(_) => Some(Role::Construct),
        Kind::Break(_) => Some(Role::Destructure),
        Kind::Switch(_) => Some(Role::Branch),
        Kind::Equal(_) => Some(Role::Compare),
        Kind::Emit(_) => Some(Role::Emit),
        Kind::Handler(_) | Kind::Await(_) | Kind::Listen(_) => Some(Role::Handle),
        Kind::Expand(_) => Some(Role::Expansion),
        Kind::Inputs(_) | Kind::Outputs(_) => Some(Role::Tunnel),
        _ => Some(Role::Value),
    }
}

impl Authoring {
    /// What the symbol `id` of this document is for the project.
    pub fn referent(&self, id: SymbolId) -> Referent {
        let symbols = &self.symbols;
        if let Some(native) = symbols.native(id) {
            let class = native.name.to_string();
            return Referent::Engine {
                class,
                member: None,
            };
        }
        if let Some((native, member)) = symbols.native_member(id) {
            return Referent::Engine {
                class: native.name.to_string(),
                member: Some(member.name.to_string()),
            };
        }
        let mut borrowed = symbols.borrowed().into_iter();
        let origin = borrowed.find(|(held, _)| *held == id);
        let here = Origin {
            document: self.id(),
            symbol: id,
        };
        Referent::Declared(origin.map_or(here, |(_, origin)| origin))
    }

    /// The identities this document has for `referent`.
    pub fn identities(&self, referent: &Referent) -> Vec<SymbolId> {
        let symbols = &self.symbols;
        match referent {
            Referent::Declared(origin) if origin.document == self.id() => {
                Vec::from([origin.symbol])
            }
            Referent::Declared(origin) => {
                let borrowed = symbols.borrowed().into_iter();
                let borrowed = borrowed.filter(|(_, held)| held == origin);
                borrowed.map(|(id, _)| id).collect()
            }
            Referent::Engine { class, member } => {
                let classes = symbols.natives.iter();
                let classes = classes.filter(|held| *held.name == **class);
                let ids = classes.flat_map(|held| match member {
                    None => Vec::from([held.id]),
                    Some(member) => {
                        let members = held.members.iter();
                        let members = members.filter(|held| *held.name == **member);
                        members.map(|held| held.id).collect()
                    }
                });
                ids.collect()
            }
        }
    }

    /// The declaration of `symbol` followed by everything that refers to it:
    /// other declarations first, then nodes in graph order and node order.
    /// Empty if nothing is declared as it.
    pub fn references(&self, symbol: SymbolId) -> Vec<Reference> {
        let symbols = &self.symbols;
        if !symbols.declares(symbol) {
            return Vec::new();
        }
        let declared_in = if let Some(function) = symbols.function(symbol) {
            Some(function.graph)
        } else if let Some(item) = symbols.expansion(symbol) {
            Some(item.graph)
        } else {
            match symbols.variable(symbol).map(|variable| variable.scope) {
                Some(Scope::Local(owner)) => symbols.function(owner).map(|owner| owner.graph),
                _ => None,
            }
        };
        let mut found = Vec::from([Reference {
            role: Role::Declaration,
            graph: declared_in,
            node: None,
        }]);
        let typed = symbols.each_default();
        let typed = typed.filter(|value| value.data_type().nominals().any(|id| id == symbol));
        let contents = symbols.contents.iter();
        let contents = contents.filter(|held| held.mentions(symbol)).map(|_| ());
        found.extend(typed.map(|_| ()).chain(contents).map(|()| Reference {
            role: Role::Type,
            graph: None,
            node: None,
        }));
        for (graph, _) in self.graphs() {
            let Some(session) = self.session(graph) else {
                continue;
            };
            for node in session.graph().nodes() {
                if let Some(role) = role_of(symbols, node, symbol) {
                    found.push(Reference {
                        role,
                        graph: Some(graph),
                        node: Some(node.id()),
                    });
                }
            }
        }
        found
    }
}
