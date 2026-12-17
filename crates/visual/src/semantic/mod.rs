//! Declarations a document owns: variables, functions and their signatures.
//!
//! Declarations are typed authoring data with persistent identities. They are
//! resolved statically into node contracts and diagnostics, the input a future
//! ahead-of-time compiler needs. Nothing in this crate evaluates them.

mod admission;
mod resolve;

pub use admission::{SymbolError, valid_identifier};

use crate::document::GraphId;
use crate::graph::{DataType, Literal, SymbolId};

/// Declarations admitted in one document, functions and variables together.
pub const MAX_SYMBOLS: usize = 4_096;
/// Parameters, and separately results, of one function.
pub const MAX_PORTS: usize = 32;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Access {
    #[default]
    ReadWrite,
    ReadOnly,
}

impl Access {
    pub const ALL: [Self; 2] = [Self::ReadWrite, Self::ReadOnly];

    pub const fn label(self) -> &'static str {
        match self {
            Self::ReadWrite => "Read and write",
            Self::ReadOnly => "Read only",
        }
    }
}

impl std::fmt::Display for Access {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.label())
    }
}

/// Where a variable is declared, which decides where it is visible.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Scope {
    /// Visible from every graph of the document.
    #[default]
    Member,
    /// Visible only from the graph of this function.
    Local(SymbolId),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Variable {
    pub id: SymbolId,
    pub name: Box<str>,
    pub default: Literal,
    pub access: Access,
    pub scope: Scope,
}

impl Variable {
    /// The declared type, which is the type of the default value.
    pub const fn ty(&self) -> DataType {
        self.default.data_type()
    }
}

/// A parameter or a result. Its identity names the pin it becomes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Port {
    pub id: SymbolId,
    pub name: Box<str>,
    /// Carries the type, and for a parameter the value used when a call
    /// leaves its input unconnected.
    pub default: Literal,
}

impl Port {
    pub const fn ty(&self) -> DataType {
        self.default.data_type()
    }
}

/// A function and the graph that holds its body. Its name is that graph's name.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Function {
    pub id: SymbolId,
    pub graph: GraphId,
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
}

/// Every declaration of a document, each list in ascending identity order.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Symbols {
    pub variables: Vec<Variable>,
    pub functions: Vec<Function>,
}

impl Symbols {
    pub fn is_empty(&self) -> bool {
        self.variables.is_empty() && self.functions.is_empty()
    }

    pub fn variable(&self, id: SymbolId) -> Option<&Variable> {
        self.variables.iter().find(|variable| variable.id == id)
    }

    pub fn function(&self, id: SymbolId) -> Option<&Function> {
        self.functions.iter().find(|function| function.id == id)
    }

    /// The function whose body is `graph`.
    pub fn function_of(&self, graph: GraphId) -> Option<&Function> {
        self.functions
            .iter()
            .find(|function| function.graph == graph)
    }

    pub fn members(&self) -> impl Iterator<Item = &Variable> {
        self.variables
            .iter()
            .filter(|variable| variable.scope == Scope::Member)
    }

    pub fn locals(&self, function: SymbolId) -> impl Iterator<Item = &Variable> {
        self.variables
            .iter()
            .filter(move |variable| variable.scope == Scope::Local(function))
    }
}
