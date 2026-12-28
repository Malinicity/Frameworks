//! Effects as data: what they are, how one is applied and what it would write.
//! The world applies them.

mod active;
mod capture;
mod component;
mod definition;
mod evaluate;
mod execution;
mod outcome;
mod query;
mod request;
mod rules;
mod spec;

pub use crate::signals::{Actor, EffectContext};
pub use active::{ActiveEffect, RemovalReason};
pub(crate) use active::{Clock, TICK_EPSILON_SECONDS};
pub(crate) use capture::CaptureEntry;
pub use capture::{
    CaptureActor, CaptureDefinition, CaptureError, CaptureLedger, CapturePolicy, CaptureValue,
};
pub use component::{
    AbilityGrant, AdditionalEffects, Component, Conditional, GrantRemoval, HookId,
};
pub use definition::{
    CueBinding, CueKind, DurationPolicy, EffectDefinition, EffectLink, Modifier, OnReapplication,
    PeriodInhibition, StackExpiration, Stacking, StackingType,
};
pub use evaluate::{Evaluation, Executed};
pub use execution::{
    ExecutionCalculation, ExecutionContext, ExecutionModifier, ExecutionOutput, ScopedModifier,
};
pub use outcome::{ApplicationResult, ApplicationStatus, EffectRefusal, EvaluationStatus, Refusal};
pub(crate) use query::Subject;
pub use query::{EffectQuery, InhibitionFilter};
pub use request::{EntityRules, Request, WriteMode};
pub use rules::{ExecuteData, ExecuteRules};
pub use spec::EffectSpec;
