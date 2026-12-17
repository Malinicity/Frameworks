//! Declarations of types, signals, classes and macros.

use super::{Origin, Port, Taken, Visibility};
use crate::document::{DocumentId, GraphId};
use crate::graph::{Literal, SymbolId};

/// Cases one enumeration may declare.
pub const MAX_CASES: usize = 64;

/// A nominal value type. Its fields are ports: each has a persistent identity,
/// a name and a typed default, and their order is the order they are shown in.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Structure {
    pub id: SymbolId,
    pub name: Box<str>,
    pub fields: Vec<Port>,
}

/// One case of an enumeration. The discriminant is assigned once and never
/// given to another case, whatever is removed or reordered later.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Case {
    pub id: SymbolId,
    pub name: Box<str>,
    pub discriminant: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Enumeration {
    pub id: SymbolId,
    pub name: Box<str>,
    /// The next discriminant to assign. It only grows.
    pub next: u32,
    pub cases: Vec<Case>,
}

impl Enumeration {
    pub fn case(&self, id: SymbolId) -> Option<&Case> {
        self.cases.iter().find(|case| case.id == id)
    }
}

/// A signal: a named event with a typed parameter list.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Signal {
    pub id: SymbolId,
    pub name: Box<str>,
    /// The class that declares it, or `None` for the document itself.
    pub owner: Option<SymbolId>,
    pub visibility: Visibility,
    pub parameters: Vec<Port>,
}

/// A nominal class. Its members are the declarations that name it as owner.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Class {
    pub id: SymbolId,
    pub name: Box<str>,
    /// A declared or imported class this one inherits from.
    pub base: Option<SymbolId>,
}

/// A class declared by another document. It is referred to by both
/// identities; the name is what it was called when it was imported. The rest
/// is what was taken of it when it was last updated.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Import {
    pub id: SymbolId,
    pub name: Box<str>,
    pub document: DocumentId,
    pub symbol: SymbolId,
    /// The classes it inherited from, nearest first.
    pub lineage: Vec<Origin>,
    pub members: Vec<Taken>,
    /// Members that could not be taken: their types belong to declarations
    /// this document has no name for.
    pub withheld: Vec<Box<str>>,
}

/// What a macro tunnel carries.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Carries {
    Execution,
    /// Data of the literal's type, with the value used while the tunnel is
    /// left unconnected.
    Data(Literal),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Tunnel {
    pub id: SymbolId,
    pub name: Box<str>,
    pub carries: Carries,
}

/// A macro or a collapsed graph, and the graph that holds its body.
///
/// A macro is named like its body graph and may be used anywhere. A collapsed
/// graph belongs to the graph it was collapsed from and keeps that scope.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Macro {
    pub id: SymbolId,
    pub graph: GraphId,
    /// The graph this was collapsed from. `None` for a reusable macro.
    pub parent: Option<GraphId>,
    pub inputs: Vec<Tunnel>,
    pub outputs: Vec<Tunnel>,
}
