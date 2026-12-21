//! What a set of attributes declares and how it guards its values.

use super::{AggregatorPolicy, Attributes};
use crate::identity::AttributeId;
use std::fmt::Debug;
use std::rc::Rc;

/// Names a set, to tell apart two that declare the same attribute.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SetId(u16);

impl SetId {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
}

/// The overridable methods of a set, with the same defaults. A rule reads the
/// values and cannot write them, so it never leaves a sibling half changed.
pub trait AttributeRules: Debug {
    fn pre_attribute_base_change(&self, _id: AttributeId, proposed: f64, _: &Attributes) -> f64 {
        proposed
    }

    fn pre_attribute_change(&self, _id: AttributeId, proposed: f64, _: &Attributes) -> f64 {
        proposed
    }

    /// Pairs of an attribute and the one it may not exceed.
    fn dependent_upper_bounds(&self) -> &[(AttributeId, AttributeId)] {
        &[]
    }

    fn aggregator_policy(&self, _id: AttributeId) -> AggregatorPolicy {
        AggregatorPolicy::All
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttributeDeclaration {
    pub id: AttributeId,
    pub base: f64,
    /// Holds a value only while an execution reads it.
    pub meta: bool,
}

/// A set as authored. Every entity that takes it gets its own values.
#[derive(Clone, Debug)]
pub struct SetDefinition {
    pub name: SetId,
    pub attributes: Vec<AttributeDeclaration>,
    pub rules: Rc<dyn AttributeRules>,
}

/// Names one adoption of a set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetHandle(pub(super) u64);
