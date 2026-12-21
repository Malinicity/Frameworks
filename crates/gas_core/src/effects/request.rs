//! What an application is evaluated against.

use super::{DurationPolicy, EffectSpec, ExecuteRules};
use crate::attributes::{Attributes, ModifierOp, Profile, SetId, stack_scaled};
use crate::identity::{AttributeId, EffectHandle};
use crate::magnitudes::MagnitudeContext;
use crate::tags::{TagCounts, TagTable};
use std::rc::Rc;

/// Instant and periodic effects write bases; the others hold contributions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteMode {
    BaseMutation,
    Contribution,
}

impl WriteMode {
    pub fn of(spec: &EffectSpec) -> Self {
        if spec.definition.policy == DurationPolicy::Instant || spec.period > 0.0 {
            Self::BaseMutation
        } else {
            Self::Contribution
        }
    }
}

/// The rules an entity's sets put on executions.
pub type EntityRules = [(SetId, Rc<dyn ExecuteRules>)];

#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    pub spec: &'a EffectSpec,
    pub stacks: u32,
    pub handle: Option<EffectHandle>,
    pub order: u64,
    pub table: &'a TagTable,
    pub target: &'a Attributes,
    pub target_tags: &'a TagCounts,
    pub source: Option<&'a Attributes>,
    pub rules: &'a EntityRules,
}

impl<'a> Request<'a> {
    pub(super) fn reading(&self) -> MagnitudeContext<'a> {
        MagnitudeContext {
            level: self.spec.level,
            captures: &self.spec.captures,
            callers: &self.spec.callers,
            source_tags: self.spec.source_tags(),
            table: self.table,
            source: self.source,
            target: Some(self.target),
            target_tags: Some(self.target_tags),
        }
    }

    pub(super) fn folded(&self) -> bool {
        self.target.profile() == Profile::ChannelFolded
    }

    pub(super) fn scaled(&self, magnitude: f64, operation: ModifierOp) -> f64 {
        if !self.spec.definition.stacking.factor_in_stack_count {
            return magnitude;
        }
        stack_scaled(
            magnitude,
            f64::from(self.stacks),
            operation,
            self.target.profile(),
        )
    }

    pub(super) fn rules_of(&self, attribute: AttributeId) -> Option<&'a Rc<dyn ExecuteRules>> {
        let set = self.target.set_of(attribute)?;
        self.rules
            .iter()
            .find(|entry| entry.0 == set)
            .map(|entry| &entry.1)
    }
}
