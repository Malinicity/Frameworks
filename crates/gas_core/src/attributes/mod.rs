//! Attributes: what an entity declares, how its modifiers compose and how
//! its values are written.

mod aggregate;
mod dependencies;
mod evaluate;
mod journal;
mod rules;
mod storage;
mod whole;
mod write;

pub use aggregate::{
    Aggregate, AggregateError, AggregatorPolicy, CHANNELS, Contribution, ModifierOp, Profile,
    Winner, aggregate, stack_scaled,
};
pub use evaluate::Evaluation;
pub use journal::{Receipt, WriteJournal};
pub use rules::{AttributeDeclaration, AttributeRules, SetDefinition, SetHandle, SetId};
pub use storage::{AttributeRef, Attributes, Reading};
pub use whole::{MAX_WHOLE, WholeRefusal};
pub use write::{BaseWrite, Mutation};

/// Why an attribute was not read or written. Nothing changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttributeError {
    NotFound,
    NonFinite,
    DivisionByZero,
    InvalidOperation,
    /// The value was written again after it was read.
    Stale,
    /// The declared capacity is used up.
    Full,
}

impl From<AggregateError> for AttributeError {
    fn from(error: AggregateError) -> Self {
        match error {
            AggregateError::DivisionByZero => Self::DivisionByZero,
            AggregateError::NonFinite => Self::NonFinite,
            AggregateError::InvalidOperation => Self::InvalidOperation,
        }
    }
}
