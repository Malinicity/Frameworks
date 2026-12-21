//! What a set of attributes says about the effects that write it.

use super::EffectSpec;
use crate::attributes::Attributes;
use crate::identity::{AttributeId, EffectHandle};
use std::fmt::Debug;

/// One base value an effect is about to write, or wrote.
#[derive(Clone, Copy, Debug)]
pub struct ExecuteData<'a> {
    pub spec: &'a EffectSpec,
    pub handle: Option<EffectHandle>,
    pub attribute: AttributeId,
    pub old_base: f64,
    pub requested: f64,
    pub(crate) proposed: f64,
    pub(crate) committed: f64,
}

impl ExecuteData<'_> {
    pub fn proposed(&self) -> f64 {
        self.proposed
    }

    pub fn committed(&self) -> f64 {
        self.committed
    }

    /// False for a number that is not one.
    pub fn propose(&mut self, value: f64) -> bool {
        if value.is_finite() {
            self.proposed = value;
        }
        value.is_finite()
    }
}

pub trait ExecuteRules: Debug {
    /// False refuses the whole application.
    fn pre_execute(&self, _data: &mut ExecuteData<'_>, _held: &Attributes) -> bool {
        true
    }

    /// After the base was written. `writes` asks for further base values,
    /// written in order.
    fn post_execute(
        &self,
        _data: &ExecuteData<'_>,
        _held: &Attributes,
        _writes: &mut Vec<(AttributeId, f64)>,
    ) {
    }
}
