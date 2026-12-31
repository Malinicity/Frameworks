use crate::graph::GraphError;
use crate::semantic::SymbolError;

/// Why a selection of nodes cannot be extracted or a node expanded.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SelectionError {
    Empty,
    Boundary,
    Pure,
    Detour,
    Entries,
    Exits,
    Effects,
    TooManyPorts,
    UntypedPort,
    Recursive,
    NotExpandable,
    OpenTunnel,
    NotStructured,
}

impl SelectionError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::Empty => "Select the nodes to extract.",
            Self::Pure => "A function call is a step of execution: include a node that runs.",
            Self::Detour => {
                "Nodes outside the selection sit between selected nodes. Include them or select less."
            }
            Self::Boundary => {
                "Entry, Return and tunnel nodes belong to their graph and cannot be moved out of it."
            }
            Self::Entries => {
                "A function has one entry: the selection is entered by execution at more than one point."
            }
            Self::Exits => {
                "A function has one exit: the selection leaves by execution through more than one path. Extract a macro instead."
            }
            Self::Effects => {
                "The selection handles a signal or awaits, which a function body cannot do."
            }
            Self::TooManyPorts => "The selection crosses more than 32 connections on one side.",
            Self::UntypedPort => {
                "A connection crossing the selection has no known type. Repair it first."
            }
            Self::Recursive => {
                "The macro would contain a use of itself and could never be expanded."
            }
            Self::NotExpandable => "Only a use of a macro or a collapsed graph can be expanded.",
            Self::OpenTunnel => {
                "A connection passes straight through the macro or depends on a tunnel default. Connect it inside first."
            }
            Self::NotStructured => "Only a structure pin can be split or recombined.",
        }
    }
}

/// Why a formula typed as text cannot become nodes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FormulaError {
    Syntax,
    /// A name that is no value where the formula is written.
    Unknown,
    NotNumber,
    /// A number or a name alone.
    Nothing,
    /// A whole number no signed 64-bit integer holds.
    IntegerRange,
}

impl FormulaError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::Syntax => "Write numbers, names, + - * / % and parentheses.",
            Self::Unknown => "A name in the formula is no variable or parameter here.",
            Self::NotNumber => "A formula reads whole and real numbers only.",
            Self::Nothing => "The formula computes nothing: it needs an operator.",
            Self::IntegerRange => "This whole number is outside the signed 64-bit range.",
        }
    }
}

/// Why a change to a document's graphs or declarations was refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StructureError {
    InvalidName,
    NameTaken,
    TooManyGraphs,
    LastGraph,
    FunctionGraph,
    MissingSymbol,
    MacroGraph,
    OwnsCollapsed,
    IncompatibleOverride,
    /// A function was to be left open to scripts, which nothing runs.
    ScriptsRetired,
    UnsuitedClass,
    InvalidImport,
    DeclaredElsewhere,
    NeedsImport,
    /// A table or a timeline is used, and they stay in their document.
    KeptHere,
    /// A timeline was asked for a class that is not a node.
    TimelineNeedsNode,
    /// A row that a dialogue or a state tree names was to be taken out.
    RowNamed,
    /// A cell of a query or a state tree reads what would be taken out.
    CellNamed,
    /// A rename would give a row that a cell reads a name no cell can say.
    CellUnsaid,
    /// A graph reads a name from where a rename cannot rewrite it.
    RenameUnfollowed,
    Unavailable,
    SeveralResults,
    Selection(SelectionError),
    Formula(FormulaError),
    Merge(crate::document::MergeError),
    /// A document offered in place of this one could not be opened.
    Candidate(crate::document::Problem),
    Graph(GraphError),
    Symbol(SymbolError),
}

impl StructureError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::Formula(error) => error.message(),
            Self::InvalidName => "A graph name must contain 1–80 characters.",
            Self::NameTaken => "Another graph in this document already has that name.",
            Self::TooManyGraphs => concat!(
                "A document holds at most ",
                crate::document::graph_limit!(),
                " graphs."
            ),
            Self::LastGraph => "A document keeps at least one graph. Close the document instead.",
            Self::FunctionGraph => {
                "This graph is the body of a function. Delete the function instead."
            }
            Self::MissingSymbol => "That declaration is no longer in the document.",
            Self::MacroGraph => "This graph is the body of a macro. Delete the macro instead.",
            Self::OwnsCollapsed => "This graph holds collapsed graphs. Expand them first.",
            Self::IncompatibleOverride => {
                "A function overrides an inherited, non-private function with the same name, parameter types and result types."
            }
            Self::ScriptsRetired => {
                "Scripts no longer replace functions. The mark can only be turned off."
            }
            Self::UnsuitedClass => {
                "The objects of this interface extend an engine class that this class does not."
            }
            Self::DeclaredElsewhere => {
                "That is declared by the engine or by another document. Change it there."
            }
            Self::NeedsImport => {
                "That uses functions or members this document does not have. Import what they belong to first."
            }
            Self::KeptHere => {
                "That uses a table or a timeline, which other documents reach only through a function of this one."
            }
            Self::TimelineNeedsNode => {
                "A timeline needs a class that is a node: only a node sees time pass."
            }
            Self::RowNamed => {
                "A dialogue or a state tree names a row that would be taken out. Change it there first."
            }
            Self::CellNamed => {
                "A query, a state tree or an input of a calculation reads a table, row or column that would be taken out. Change what reads it first."
            }
            Self::CellUnsaid => {
                "A query or a state tree reads this by name, and its cell cannot hold a space, a dot, a quote or @. Use another name, or change the cell first."
            }
            Self::RenameUnfollowed => {
                "A graph takes the old name from a node or a variable that other things read too, so it was not renamed. Write the name on the ability node first."
            }
            Self::InvalidImport => "That class is declared here or is already imported.",
            Self::Unavailable => {
                "A type of that member cannot be stated here. Refresh the project catalog."
            }
            Self::SeveralResults => "A function called by its name gives at most one result.",
            Self::Selection(error) => error.message(),
            Self::Merge(error) => error.message(),
            Self::Candidate(problem) => problem.message(),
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
