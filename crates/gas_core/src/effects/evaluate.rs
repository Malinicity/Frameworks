//! What one application would write, worked out before anything changes.

use super::{
    EffectSpec, EvaluationStatus, ExecuteData, ExecutionContext, ExecutionOutput, Modifier,
    Refusal, Request, WriteMode,
};
use crate::attributes::{
    AggregateError, AggregatorPolicy, AttributeError, BaseWrite, Contribution, ModifierOp,
    aggregate, stack_scaled,
};
use crate::effects::execution::last_channel;
use crate::effects::{CaptureActor, CapturePolicy};
use crate::identity::AttributeId;
use crate::magnitudes::{Magnitude, MagnitudeError};
use crate::values::{RandomSource, is_zero_approx};

/// A base write an execution rule heard about.
#[derive(Clone, Copy, Debug)]
pub struct Executed {
    pub write: BaseWrite,
    pub old_base: f64,
    pub requested: f64,
    pub proposed: f64,
}

/// The answer, and the storage it is worked out in.
#[derive(Debug, Default)]
pub struct Evaluation {
    pub executed: Vec<Executed>,
    pub writes: Vec<BaseWrite>,
    pub contributions: Vec<Contribution>,
    pub output: ExecutionOutput,
    pub magnitudes: Vec<f64>,
    /// The rolls of the executions, one after another in their order.
    rolls: Vec<f64>,
    /// The attributes the modifiers aim at, each once.
    targets: Vec<AttributeId>,
    /// The writes of the executions, as contributions.
    executions: Vec<Contribution>,
}

fn magnitude_status(error: MagnitudeError) -> EvaluationStatus {
    match error {
        MagnitudeError::MissingCapture => EvaluationStatus::MissingCapture,
        MagnitudeError::MissingSetByCaller => EvaluationStatus::MissingSetByCaller,
        MagnitudeError::AttributeNotFound => EvaluationStatus::AttributeNotFound,
        MagnitudeError::CalculationFailed => EvaluationStatus::MagnitudeCalculationFailed,
        MagnitudeError::NonFinite => EvaluationStatus::NonFinite,
    }
}

fn aggregate_status(error: AggregateError) -> EvaluationStatus {
    match error {
        AggregateError::DivisionByZero => EvaluationStatus::DivisionByZero,
        AggregateError::NonFinite => EvaluationStatus::NonFinite,
        AggregateError::InvalidOperation => EvaluationStatus::InvalidOperation,
    }
}

fn attribute_status(error: AttributeError) -> EvaluationStatus {
    match error {
        AttributeError::NotFound => EvaluationStatus::AttributeNotFound,
        AttributeError::NonFinite => EvaluationStatus::NonFinite,
        AttributeError::DivisionByZero => EvaluationStatus::DivisionByZero,
        _ => EvaluationStatus::InvalidOperation,
    }
}

/// A live reading of the very attribute the modifier writes.
fn is_self_cycle(modifier: &Modifier) -> bool {
    let Magnitude::AttributeBased(based) = &modifier.magnitude else {
        return false;
    };
    based.capture.policy == CapturePolicy::Live
        && based.capture.actor == CaptureActor::Target
        && based.capture.attribute.attribute == modifier.attribute.attribute
}

impl Evaluation {
    pub fn clear(&mut self) {
        self.executed.clear();
        self.writes.clear();
        self.contributions.clear();
        self.output.clear();
        self.magnitudes.clear();
        self.targets.clear();
        self.executions.clear();
    }

    /// Draw what the executions of `spec` roll, before `run` works it out.
    pub fn draw(&mut self, spec: &EffectSpec, random: &mut dyn RandomSource) {
        self.rolls.clear();
        for execution in &spec.definition.executions {
            for _ in 0..execution.rolls() {
                self.rolls.push(f64::from(random.randf()));
            }
        }
    }

    pub fn changed_a_number(&self) -> bool {
        !self.writes.is_empty() || !self.contributions.is_empty()
    }

    /// Work out an application. On refusal nothing here is to be committed.
    pub fn run(&mut self, request: &Request<'_>) -> Result<(), Refusal> {
        self.clear();
        self.resolve_magnitudes(request)?;
        self.execute(request);
        if request.spec.invalid_override {
            return Err(Refusal::of(EvaluationStatus::InvalidModifierIndex));
        }
        self.collect(request)?;
        self.stage_execution_writes(request)?;
        match WriteMode::of(request.spec) {
            WriteMode::Contribution => self.build_contributions(request),
            WriteMode::BaseMutation => self.stage_modifier_writes(request),
        }
    }

    fn resolve_magnitudes(&mut self, request: &Request<'_>) -> Result<(), Refusal> {
        let reading = request.reading();
        for modifier in &request.spec.definition.modifiers {
            let attribute = modifier.attribute.attribute;
            if is_self_cycle(modifier) {
                return Err(Refusal::new(
                    EvaluationStatus::LiveMagnitudeCycle,
                    attribute,
                ));
            }
            let resolved = modifier
                .magnitude
                .resolve(&reading)
                .map_err(|error| Refusal::new(magnitude_status(error), attribute))?;
            self.magnitudes.push(resolved);
        }
        Ok(())
    }

    fn execute(&mut self, request: &Request<'_>) {
        let mut left = self.rolls.as_slice();
        for execution in &request.spec.definition.executions {
            // Without its draw an execution is given no rolls at all.
            let wanted = execution.rolls().min(left.len());
            let (rolls, rest) = left.split_at(wanted);
            left = rest;
            let context = ExecutionContext {
                spec: request.spec,
                stacks: request.stacks,
                reading: request.reading(),
                magnitudes: &self.magnitudes,
                scoped: execution.scoped_modifiers(),
                profile: request.target.profile(),
                rolls,
            };
            execution.execute(&context, &mut self.output);
        }
    }

    /// The writes of the executions and the targets of the modifiers.
    fn collect(&mut self, request: &Request<'_>) -> Result<(), Refusal> {
        let factor = if request.folded() && !self.output.stacks_handled {
            request.stacks
        } else {
            1
        };
        for (index, modifier) in self.output.modifiers.iter().enumerate() {
            let attribute = modifier.attribute.attribute;
            if request.target.read(modifier.attribute).is_none() {
                return Err(Refusal::new(EvaluationStatus::AttributeNotFound, attribute));
            }
            self.executions.push(Contribution {
                attribute,
                op: modifier.operation,
                magnitude: stack_scaled(
                    modifier.magnitude,
                    f64::from(factor),
                    modifier.operation,
                    request.target.profile(),
                ),
                channel: 0,
                modifier_index: index as u32,
                application: request.order,
            });
        }
        for modifier in &request.spec.definition.modifiers {
            let attribute = modifier.attribute.attribute;
            if !self.targets.contains(&attribute) {
                self.targets.push(attribute);
            }
        }
        let ambiguous = self
            .executions
            .iter()
            .map(|write| write.attribute)
            .chain(self.targets.iter().copied())
            .find(|attribute| request.target.is_ambiguous(*attribute));
        match ambiguous {
            Some(attribute) => Err(Refusal::new(
                EvaluationStatus::AmbiguousAttributeWrite,
                attribute,
            )),
            None => Ok(()),
        }
    }

    /// The base with the execution writes composed over it.
    fn executed_base(&self, request: &Request<'_>, attribute: AttributeId) -> Result<f64, Refusal> {
        let base = request
            .target
            .base(attribute)
            .ok_or(Refusal::new(EvaluationStatus::AttributeNotFound, attribute))?;
        let writes = self
            .executions
            .iter()
            .filter(|write| write.attribute == attribute);
        aggregate(
            base,
            writes,
            AggregatorPolicy::All,
            request.target.profile(),
            last_channel(),
        )
        .map(|made| made.value)
        .map_err(|error| Refusal::new(aggregate_status(error), attribute))
    }

    fn stage(
        &mut self,
        request: &Request<'_>,
        attribute: AttributeId,
        requested: f64,
    ) -> Result<(), Refusal> {
        let refused = |status| Refusal::new(status, attribute);
        let old_base = request
            .target
            .base(attribute)
            .ok_or(refused(EvaluationStatus::ExecuteRejected))?;
        let mut data = ExecuteData {
            spec: request.spec,
            handle: request.handle,
            attribute,
            old_base,
            requested,
            proposed: requested,
            committed: requested,
        };
        if let Some(rules) = request.rules_of(attribute)
            && !rules.pre_execute(&mut data, request.target)
        {
            return Err(refused(EvaluationStatus::ExecuteRejected));
        }
        let write = request
            .target
            .stage_base_write(attribute, data.proposed)
            .map_err(|error| refused(attribute_status(error)))?;
        if !write.committed().is_finite() {
            return Err(refused(EvaluationStatus::NonFinite));
        }
        self.writes.push(write);
        self.executed.push(Executed {
            write,
            old_base,
            requested,
            proposed: data.proposed,
        });
        Ok(())
    }

    fn stage_execution_writes(&mut self, request: &Request<'_>) -> Result<(), Refusal> {
        let base_mode = WriteMode::of(request.spec) == WriteMode::BaseMutation;
        for index in 0..self.executions.len() {
            let Some(attribute) = self.executions.get(index).map(|write| write.attribute) else {
                continue;
            };
            let seen = self
                .executions
                .iter()
                .take(index)
                .any(|write| write.attribute == attribute);
            if seen || (base_mode && self.targets.contains(&attribute)) {
                continue;
            }
            let composed = self.executed_base(request, attribute)?;
            self.stage(request, attribute, composed)?;
        }
        Ok(())
    }

    fn build_contributions(&mut self, request: &Request<'_>) -> Result<(), Refusal> {
        for &attribute in &self.targets {
            if request.target.base(attribute).is_none() {
                return Err(Refusal::new(EvaluationStatus::AttributeNotFound, attribute));
            }
            if request.target.is_meta(attribute) {
                return Err(Refusal::new(
                    EvaluationStatus::MetaAttributeCannotPersist,
                    attribute,
                ));
            }
        }
        for (index, modifier) in request.spec.definition.modifiers.iter().enumerate() {
            let attribute = modifier.attribute.attribute;
            let qualified = modifier
                .source_requirements
                .matches_tags(request.table, request.spec.source_tags())
                && modifier.target_requirements.matches(request.target_tags);
            if !qualified {
                continue;
            }
            let Some(number) = self.number(request.spec, index) else {
                continue;
            };
            let magnitude = request.scaled(number, modifier.operation);
            if !magnitude.is_finite() {
                return Err(Refusal::new(EvaluationStatus::NonFinite, attribute));
            }
            if modifier.operation == ModifierOp::Divide && is_zero_approx(magnitude) {
                return Err(Refusal::new(EvaluationStatus::DivisionByZero, attribute));
            }
            self.contributions.push(Contribution {
                attribute,
                op: modifier.operation,
                magnitude,
                channel: modifier.channel,
                modifier_index: index as u32,
                application: request.order,
            });
        }
        request
            .target
            .validate(&self.contributions)
            .map_err(|(attribute, error)| Refusal::new(attribute_status(error), attribute))
    }

    /// The number of a modifier, with any override the spec carries. Every
    /// modifier was resolved, so there is one for each.
    fn number(&self, spec: &EffectSpec, modifier: usize) -> Option<f64> {
        spec.overridden(modifier)
            .or_else(|| self.magnitudes.get(modifier).copied())
    }

    fn stage_modifier_writes(&mut self, request: &Request<'_>) -> Result<(), Refusal> {
        for index in 0..self.targets.len() {
            let Some(attribute) = self.targets.get(index).copied() else {
                continue;
            };
            let base = self.executed_base(request, attribute)?;
            let composed = self.compose_modifiers(request, attribute, base)?;
            self.stage(request, attribute, composed)?;
        }
        Ok(())
    }

    /// Modifiers written straight to a base, which know four operations.
    fn compose_modifiers(
        &self,
        request: &Request<'_>,
        attribute: AttributeId,
        base: f64,
    ) -> Result<f64, Refusal> {
        let refused = |status| Refusal::new(status, attribute);
        let (mut added, mut multiplied, mut divided) = (0.0, 1.0, 1.0);
        let mut winner = None;
        for (index, modifier) in request.spec.definition.modifiers.iter().enumerate() {
            if modifier.attribute.attribute != attribute {
                continue;
            }
            let Some(number) = self.number(request.spec, index) else {
                continue;
            };
            let magnitude = request.scaled(number, modifier.operation);
            if !magnitude.is_finite() {
                return Err(refused(EvaluationStatus::NonFinite));
            }
            match modifier.operation {
                ModifierOp::Add => added += magnitude,
                ModifierOp::Multiply => multiplied *= magnitude,
                ModifierOp::Divide => {
                    if is_zero_approx(magnitude) {
                        return Err(refused(EvaluationStatus::DivisionByZero));
                    }
                    divided *= magnitude;
                }
                ModifierOp::Override => winner = Some(magnitude),
                _ => return Err(refused(EvaluationStatus::InvalidOperation)),
            }
        }
        let composed = match winner {
            Some(magnitude) => magnitude,
            None => ((base + added) * multiplied) / divided,
        };
        if composed.is_finite() {
            Ok(composed)
        } else {
            Err(refused(EvaluationStatus::NonFinite))
        }
    }
}
