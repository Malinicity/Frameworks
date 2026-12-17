use crate::graph::GraphError;
use crate::semantic::SymbolError;

/// Why a change to a document's graphs or declarations was refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StructureError {
    InvalidName,
    NameTaken,
    TooManyGraphs,
    LastGraph,
    FunctionGraph,
    MissingSymbol,
    Graph(GraphError),
    Symbol(SymbolError),
}

impl StructureError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::InvalidName => "A graph name must contain 1–80 characters.",
            Self::NameTaken => "Another graph in this document already has that name.",
            Self::TooManyGraphs => "A document holds at most 64 graphs.",
            Self::LastGraph => "A document keeps at least one graph. Close the document instead.",
            Self::FunctionGraph => {
                "This graph is the body of a function. Delete the function instead."
            }
            Self::MissingSymbol => "That declaration is no longer in the document.",
            Self::Graph(error) => error.message(),
            Self::Symbol(error) => error.message(),
        }
    }
}

impl From<GraphError> for StructureError {
    fn from(error: GraphError) -> Self {
        Self::Graph(error)
    }
}

impl From<SymbolError> for StructureError {
    fn from(error: SymbolError) -> Self {
        Self::Symbol(error)
    }
}
