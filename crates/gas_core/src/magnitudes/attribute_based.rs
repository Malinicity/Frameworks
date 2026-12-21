//! A magnitude read from an attribute of the source or of the target.

use super::{Curve, MagnitudeContext, MagnitudeError, Shape, finite};
use crate::attributes::AttributeError;
use crate::effects::{CaptureActor, CaptureDefinition, CaptureValue};
use crate::tags::TagQuery;
use std::rc::Rc;

/// Which reading of the captured attribute is taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Calculation {
    /// The captured value.
    Magnitude,
    BaseValue,
    /// The current value without the base.
    Bonus,
    /// The composition up to an evaluation channel.
    UpToChannel(u8),
}

#[derive(Clone, Debug)]
pub struct AttributeBased {
    pub capture: CaptureDefinition,
    pub calculation: Calculation,
    pub shape: Shape,
    /// Applied to the finished number.
    pub curve: Option<Rc<Curve>>,
    /// Unmet, the magnitude is worth nothing.
    pub source_requirements: TagQuery,
    pub target_requirements: TagQuery,
}

impl AttributeBased {
    fn twin(&self, value: CaptureValue) -> CaptureDefinition {
        CaptureDefinition {
            value,
            ..self.capture
        }
    }

    pub(super) fn required_captures(&self, mut need: impl FnMut(CaptureDefinition)) {
        need(self.capture);
        if matches!(
            self.calculation,
            Calculation::BaseValue | Calculation::Bonus
        ) {
            need(self.twin(CaptureValue::Base));
        }
        if self.calculation == Calculation::Bonus {
            need(self.twin(CaptureValue::Current));
        }
    }

    fn qualifies(&self, context: &MagnitudeContext<'_>) -> bool {
        self.source_requirements
            .matches_tags(context.table, context.source_tags)
            && (self.target_requirements.is_empty()
                || context
                    .target_tags
                    .is_some_and(|held| self.target_requirements.matches(held)))
    }

    fn up_to_channel(
        &self,
        context: &MagnitudeContext<'_>,
        channel: u8,
    ) -> Result<f64, MagnitudeError> {
        let held = match self.capture.actor {
            CaptureActor::Source => context.source,
            CaptureActor::Target => context.target,
        };
        held.ok_or(MagnitudeError::MissingCapture)?
            .value_up_to_channel(self.capture.attribute, channel)
            .map_err(|error| match error {
                AttributeError::NotFound => MagnitudeError::AttributeNotFound,
                _ => MagnitudeError::CalculationFailed,
            })
    }

    pub(super) fn resolve(&self, context: &MagnitudeContext<'_>) -> Result<f64, MagnitudeError> {
        let captured = context.captured(&self.capture)?;
        if !self.qualifies(context) {
            return Ok(0.0);
        }
        let reading = match self.calculation {
            Calculation::Magnitude => captured,
            Calculation::BaseValue => context.captured(&self.twin(CaptureValue::Base))?,
            Calculation::Bonus => {
                let base = context.captured(&self.twin(CaptureValue::Base))?;
                context.captured(&self.twin(CaptureValue::Current))? - base
            }
            Calculation::UpToChannel(channel) => self.up_to_channel(context, channel)?,
        };
        let level = context.level;
        let shaped = ((reading + self.shape.pre_add(level)) * self.shape.coefficient(level))
            + self.shape.post_add(level);
        finite(
            self.curve
                .as_ref()
                .map_or(shaped, |curve| curve.sample(shaped)),
        )
    }
}
