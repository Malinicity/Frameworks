#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GraphError {
    StaleRevision,
    /// What would change belongs to another document or to the engine.
    DeclaredElsewhere,
    MissingNode,
    MissingFrame,
    InvalidFrameSize,
    InvalidPin,
    IncompatibleType,
    NeedsConversion,
    Unresolved,
    OutOfScope,
    Inaccessible,
    Recursive,
    InvalidLiteral,
    /// What a breakpoint was asked to do cannot be done.
    InvalidBreakpoint,
    SelfConnection,
    DataCycle,
    SeveralConnections,
    Contended,
    InvalidTitle,
    InvalidSelection,
    NoChange,
    Capacity,
    TooManyConnections,
    HistoryFull,
    Exhausted,
}

impl GraphError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::DeclaredElsewhere => {
                "That belongs to another document or to the engine. Change it there."
            }
            Self::StaleRevision => "Document changed; retry the operation.",
            Self::MissingNode => "The node is no longer present.",
            Self::MissingFrame => "The comment frame is no longer present.",
            Self::InvalidFrameSize => {
                "Comment frame bounds exceed the admitted size or coordinate range."
            }
            Self::InvalidPin => "Choose a valid output and input.",
            Self::IncompatibleType => "Pin types do not match.",
            Self::NeedsConversion => {
                "Pin types do not match. Add a conversion node between i64 and f64."
            }
            Self::Unresolved => "That node refers to a declaration this document does not have.",
            Self::OutOfScope => "That declaration is not visible from this graph.",
            Self::Inaccessible => "That member is not accessible from this graph.",
            Self::Recursive => "A macro cannot contain a use of itself.",
            Self::InvalidLiteral => "That value does not match the node's type.",
            Self::InvalidBreakpoint => {
                "A breakpoint reads whole numbers, decimals and booleans of its function, compared with a value of the same type."
            }
            Self::SelfConnection => "Connect pins on different nodes.",
            Self::DataCycle => "Data dependencies cannot form a cycle.",
            Self::SeveralConnections => {
                "Several connections arrive here. Break one of them, or break all."
            }
            Self::Contended => "Two connections claim the same pin.",
            Self::InvalidTitle => "Enter a title of 1–80 characters.",
            Self::InvalidSelection => "Selection must contain unique ordered node identities.",
            Self::NoChange => "No document change.",
            Self::Capacity => "Reserved edit capacity exhausted.",
            Self::TooManyConnections => "A graph holds at most 32768 connections.",
            Self::HistoryFull => {
                "The undo history is full. Undo a step, or save and reopen the document to continue."
            }
            Self::Exhausted => "Document identity or revision limit reached.",
        }
    }
}
