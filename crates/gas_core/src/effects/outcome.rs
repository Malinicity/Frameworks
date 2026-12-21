//! What an application answers.

use crate::identity::{AttributeId, EffectHandle};

/// Why the numbers of an effect could not be worked out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvaluationStatus {
    InvalidSpec,
    AttributeNotFound,
    InvalidOperation,
    InvalidModifierIndex,
    AmbiguousAttributeWrite,
    DivisionByZero,
    NonFinite,
    InvalidMagnitudeDefinition,
    MissingCapture,
    MissingSetByCaller,
    MagnitudeCalculationFailed,
    LiveMagnitudeCycle,
    ExecuteRejected,
    MetaAttributeCannotPersist,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub status: EvaluationStatus,
    pub attribute: Option<AttributeId>,
}

impl Refusal {
    pub fn new(status: EvaluationStatus, attribute: AttributeId) -> Self {
        Self {
            status,
            attribute: Some(attribute),
        }
    }

    pub fn of(status: EvaluationStatus) -> Self {
        Self {
            status,
            attribute: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplicationStatus {
    Success,
    InvalidSpec,
    InvalidDefinition,
    ComponentRejected,
    EvaluationFailed(Refusal),
    Immune,
    StackOverflowDenied,
    ChainDepthExceeded,
    RollbackFailed,
    /// The target holds as many effects or modifiers as were declared.
    CapacityExceeded,
}

/// An instant effect succeeds without a handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ApplicationResult {
    pub status: ApplicationStatus,
    pub handle: Option<EffectHandle>,
}

impl ApplicationResult {
    pub fn is_ok(&self) -> bool {
        self.status == ApplicationStatus::Success
    }

    pub(crate) fn refused(status: ApplicationStatus) -> Self {
        Self {
            status,
            handle: None,
        }
    }

    pub(crate) fn applied(handle: Option<EffectHandle>) -> Self {
        Self {
            status: ApplicationStatus::Success,
            handle,
        }
    }
}

/// Why a change to an active effect was not made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectRefusal {
    HandleNotFound,
    InvalidValue,
    InvalidOperation,
    EvaluationFailed,
}
