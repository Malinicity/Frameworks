//! Formulas of a game that write several attributes at once.

use super::{EffectLink, EffectSpec};
use crate::attributes::{
    AggregatorPolicy, AttributeRef, CHANNELS, Contribution, ModifierOp, Profile, aggregate,
};
use crate::effects::CaptureDefinition;
use crate::identity::AttributeId;
use crate::magnitudes::{Magnitude, MagnitudeContext, MagnitudeError};
use crate::tags::{Match, TagId, TagQuery};
use std::fmt::Debug;

/// A modifier an execution applies to the values it captures.
#[derive(Clone, Debug)]
pub struct ScopedModifier {
    pub attribute: AttributeId,
    pub operation: ModifierOp,
    /// Without one the operation changes nothing.
    pub magnitude: Option<Magnitude>,
    pub channel: u8,
    pub source_requirements: TagQuery,
    pub target_requirements: TagQuery,
}

fn identity(operation: ModifierOp) -> f64 {
    match operation {
        ModifierOp::Multiply
        | ModifierOp::Divide
        | ModifierOp::MultiplyAdditive
        | ModifierOp::DivideAdditive
        | ModifierOp::MultiplyCompound => 1.0,
        ModifierOp::Add | ModifierOp::Override | ModifierOp::AddFinal => 0.0,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ExecutionModifier {
    pub attribute: AttributeRef,
    pub operation: ModifierOp,
    pub magnitude: f64,
}

/// What an execution asks for.
#[derive(Debug, Default)]
pub struct ExecutionOutput {
    pub modifiers: Vec<ExecutionModifier>,
    /// Effects to apply when the execution is committed.
    pub conditional: Vec<EffectLink>,
    pub suppress_cues: bool,
    /// The execution counted the stacks itself.
    pub stacks_handled: bool,
}

impl ExecutionOutput {
    pub fn add(&mut self, attribute: AttributeId, magnitude: f64) {
        self.modifiers.push(ExecutionModifier {
            attribute: AttributeRef {
                set: None,
                attribute,
            },
            operation: ModifierOp::Add,
            magnitude,
        });
    }

    pub(crate) fn clear(&mut self) {
        self.modifiers.clear();
        self.conditional.clear();
        self.suppress_cues = false;
        self.stacks_handled = false;
    }
}

/// What an execution may read.
#[derive(Clone, Copy, Debug)]
pub struct ExecutionContext<'a> {
    pub spec: &'a EffectSpec,
    pub stacks: u32,
    pub reading: MagnitudeContext<'a>,
    /// The resolved number of each modifier of the effect.
    pub magnitudes: &'a [f64],
    pub(crate) scoped: &'a [ScopedModifier],
    pub(crate) profile: Profile,
    /// The numbers from 0 to 1 the execution asked for, drawn from the world's
    /// source for this run of it.
    pub rolls: &'a [f64],
}

impl ExecutionContext<'_> {
    pub fn passed_in_tags(&self) -> &[TagId] {
        &self.spec.passed_in_tags
    }

    /// Whether the source held the tag, or a child of it, when the spec was made.
    pub fn source_has(&self, tag: TagId) -> bool {
        self.reading.table.any_is_a(self.reading.source_tags, tag)
    }

    /// Whether the target holds the tag, or a child of it, now.
    pub fn target_has(&self, tag: TagId) -> bool {
        self.reading
            .target_tags
            .is_some_and(|held| held.has(tag, Match::Hierarchical))
    }

    /// The number of a modifier, with any override the spec carries.
    pub fn magnitude(&self, modifier: usize) -> Option<f64> {
        self.spec
            .overridden(modifier)
            .or_else(|| self.magnitudes.get(modifier).copied())
    }

    /// A captured value as the scoped modifiers leave it.
    pub fn captured(&self, definition: &CaptureDefinition) -> Result<f64, MagnitudeError> {
        let read = self.reading.captured(definition)?;
        Ok(self.adjust(definition.attribute.attribute, read))
    }

    fn qualifies(&self, modifier: &ScopedModifier) -> bool {
        modifier
            .source_requirements
            .matches_tags(self.reading.table, self.reading.source_tags)
            && (modifier.target_requirements.is_empty()
                || self
                    .reading
                    .target_tags
                    .is_some_and(|held| modifier.target_requirements.matches(held)))
    }

    /// Compose the scoped modifiers of `attribute` over a value.
    pub fn adjust(&self, attribute: AttributeId, value: f64) -> f64 {
        let writes: Vec<Contribution> = self
            .scoped
            .iter()
            .enumerate()
            .filter(|(_, modifier)| modifier.attribute == attribute && self.qualifies(modifier))
            .map(|(index, modifier)| {
                let resolved = modifier
                    .magnitude
                    .as_ref()
                    .and_then(|magnitude| magnitude.resolve(&self.reading).ok());
                Contribution {
                    attribute,
                    op: modifier.operation,
                    magnitude: match resolved {
                        Some(magnitude) => magnitude,
                        None => identity(modifier.operation),
                    },
                    channel: modifier.channel,
                    modifier_index: index as u32,
                    application: 0,
                }
            })
            .collect();
        if writes.is_empty() {
            return value;
        }
        match aggregate(
            value,
            &writes,
            AggregatorPolicy::All,
            self.profile,
            last_channel(),
        ) {
            Ok(made) => made.value,
            Err(_) => value,
        }
    }
}

/// The channel that takes every channel in.
pub(crate) fn last_channel() -> u8 {
    (CHANNELS - 1) as u8
}

/// A game's own formula over an application.
pub trait ExecutionCalculation: Debug {
    fn required_captures(&self) -> &[CaptureDefinition] {
        &[]
    }

    fn scoped_modifiers(&self) -> &[ScopedModifier] {
        &[]
    }

    /// The attributes it may write, for queries that ask.
    fn declared_outputs(&self) -> &[AttributeId] {
        &[]
    }

    /// How many rolls each run reads. None is drawn for an execution without.
    fn rolls(&self) -> usize {
        0
    }

    fn execute(&self, context: &ExecutionContext<'_>, output: &mut ExecutionOutput);
}
