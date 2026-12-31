//! The numbers a modifier or an execution asks for.

mod attribute_based;
mod curve;

pub use attribute_based::{AttributeBased, Calculation};
pub use curve::{Curve, CurvePoint};

use crate::attributes::Attributes;
use crate::effects::{CaptureDefinition, CaptureError, CaptureLedger};
use crate::tags::{TagCounts, TagId, TagTable};
use std::fmt::Debug;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MagnitudeError {
    MissingCapture,
    MissingSetByCaller,
    AttributeNotFound,
    CalculationFailed,
    NonFinite,
}

impl From<CaptureError> for MagnitudeError {
    fn from(error: CaptureError) -> Self {
        match error {
            CaptureError::SourceMissing | CaptureError::TargetMissing => Self::MissingCapture,
            CaptureError::NotFound => Self::AttributeNotFound,
            CaptureError::NonFinite => Self::NonFinite,
        }
    }
}

fn finite(value: f64) -> Result<f64, MagnitudeError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(MagnitudeError::NonFinite)
    }
}

/// What a magnitude may read while it resolves.
#[derive(Clone, Copy, Debug)]
pub struct MagnitudeContext<'a> {
    pub level: f64,
    pub captures: &'a CaptureLedger,
    /// The values the caller put on the spec.
    pub callers: &'a [(TagId, f64)],
    /// The source's tags as they were captured.
    pub source_tags: &'a [TagId],
    pub table: &'a TagTable,
    pub source: Option<&'a Attributes>,
    pub target: Option<&'a Attributes>,
    /// The target's tags now.
    pub target_tags: Option<&'a TagCounts>,
}

impl MagnitudeContext<'_> {
    pub fn captured(&self, definition: &CaptureDefinition) -> Result<f64, MagnitudeError> {
        Ok(self
            .captures
            .resolve(definition, self.source, self.target)?)
    }
}

/// A number that a curve may scale by level.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scalable {
    pub value: f64,
    pub curve: Option<Rc<Curve>>,
}

impl Scalable {
    pub fn flat(value: f64) -> Self {
        Self { value, curve: None }
    }

    /// One value for each level from 1, as a row of a curve table: see [`Curve::by_level`].
    pub fn by_level(values: &[f64]) -> Self {
        Self {
            value: 1.0,
            curve: Some(Rc::new(Curve::by_level(values.to_vec()))),
        }
    }

    pub fn evaluate(&self, level: f64) -> f64 {
        match &self.curve {
            Some(curve) => curve.sample(level) * self.value,
            None => self.value,
        }
    }
}

/// The dials around a reading. A missing one does nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub coefficient: Option<Scalable>,
    pub pre_add: Option<Scalable>,
    pub post_add: Option<Scalable>,
}

impl Shape {
    fn coefficient(&self, level: f64) -> f64 {
        self.coefficient
            .as_ref()
            .map_or(1.0, |scalar| scalar.evaluate(level))
    }

    fn pre_add(&self, level: f64) -> f64 {
        self.pre_add
            .as_ref()
            .map_or(0.0, |scalar| scalar.evaluate(level))
    }

    fn post_add(&self, level: f64) -> f64 {
        self.post_add
            .as_ref()
            .map_or(0.0, |scalar| scalar.evaluate(level))
    }
}

/// A number the caller puts on the spec under a tag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SetByCaller {
    pub tag: TagId,
    pub default: f64,
    pub required: bool,
}

/// A game's own formula.
pub trait MagnitudeCalculation: Debug {
    fn required_captures(&self) -> &[CaptureDefinition] {
        &[]
    }

    fn calculate(&self, context: &MagnitudeContext<'_>) -> Result<f64, MagnitudeError>;
}

/// A calculation with its dials and a last curve.
#[derive(Clone, Debug)]
pub struct Custom {
    pub calculation: Rc<dyn MagnitudeCalculation>,
    pub shape: Shape,
    pub curve: Option<Rc<Curve>>,
}

impl Custom {
    fn resolve(&self, context: &MagnitudeContext<'_>) -> Result<f64, MagnitudeError> {
        let raw = finite(self.calculation.calculate(context)?)?;
        let mut value = raw + self.shape.pre_add(context.level);
        value *= self.shape.coefficient(context.level);
        if let Some(curve) = &self.curve {
            value = curve.sample(value);
        }
        finite(value + self.shape.post_add(context.level))
    }
}

#[derive(Clone, Debug)]
pub enum Magnitude {
    Scalable(Scalable),
    AttributeBased(Box<AttributeBased>),
    SetByCaller(SetByCaller),
    Custom(Custom),
}

impl Magnitude {
    /// Name every capture the spec has to hold for this magnitude.
    pub fn required_captures(&self, mut need: impl FnMut(CaptureDefinition)) {
        match self {
            Self::AttributeBased(based) => based.required_captures(need),
            Self::Custom(custom) => {
                for &definition in custom.calculation.required_captures() {
                    need(definition);
                }
            }
            Self::Scalable(_) | Self::SetByCaller(_) => {}
        }
    }

    pub fn resolve(&self, context: &MagnitudeContext<'_>) -> Result<f64, MagnitudeError> {
        match self {
            Self::Scalable(scalar) => finite(scalar.evaluate(context.level)),
            Self::AttributeBased(based) => based.resolve(context),
            Self::SetByCaller(caller) => {
                let supplied = context.callers.iter().find(|(tag, _)| *tag == caller.tag);
                match supplied {
                    Some(&(_, value)) => Ok(value),
                    None if caller.required => Err(MagnitudeError::MissingSetByCaller),
                    None => Ok(caller.default),
                }
            }
            Self::Custom(custom) => custom.resolve(context),
        }
    }
}
