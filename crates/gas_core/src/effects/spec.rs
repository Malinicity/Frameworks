//! One application of an effect: the definition with a level, who causes it,
//! and the values the caller and the captures put on it.

use super::{CaptureLedger, EffectDefinition};
use crate::identity::EntityId;
use crate::signals::{EffectContext, TargetData};
use crate::tags::TagId;
use std::rc::Rc;

#[derive(Clone, Debug)]
pub struct EffectSpec {
    pub definition: Rc<EffectDefinition>,
    pub context: EffectContext,
    pub source: Option<EntityId>,
    pub level: f64,
    pub duration: f64,
    pub period: f64,
    pub turns: u32,
    pub stack_count: u32,
    pub chain_depth: u32,
    /// Asset tags added to this application.
    pub dynamic_tags: Vec<TagId>,
    /// Given to the executions.
    pub passed_in_tags: Vec<TagId>,
    /// What this application was aimed with.
    pub aimed: Option<Rc<TargetData>>,
    pub(crate) callers: Vec<(TagId, f64)>,
    pub(crate) overrides: Vec<(usize, f64)>,
    pub(crate) invalid_override: bool,
    pub(crate) source_tags: Option<Vec<TagId>>,
    pub(crate) captures: CaptureLedger,
}

impl EffectSpec {
    pub fn new(definition: Rc<EffectDefinition>, context: EffectContext, level: f64) -> Self {
        Self {
            context,
            source: None,
            level,
            duration: definition.duration.max(0.0),
            period: definition.period,
            turns: definition.turns,
            stack_count: 1,
            chain_depth: 0,
            dynamic_tags: Vec::new(),
            passed_in_tags: Vec::new(),
            aimed: None,
            callers: Vec::new(),
            overrides: Vec::new(),
            invalid_override: false,
            source_tags: None,
            captures: CaptureLedger::default(),
            definition,
        }
    }

    /// False for a number that is not one.
    pub fn set_by_caller(&mut self, tag: TagId, value: f64) -> bool {
        if !value.is_finite() {
            return false;
        }
        match self.callers.iter_mut().find(|entry| entry.0 == tag) {
            Some(entry) => entry.1 = value,
            None => self.callers.push((tag, value)),
        }
        true
    }

    pub fn caller(&self, tag: TagId) -> Option<f64> {
        self.callers
            .iter()
            .find(|entry| entry.0 == tag)
            .map(|entry| entry.1)
    }

    /// Replace the number of one modifier. A modifier that does not exist
    /// makes the application refuse.
    pub fn override_magnitude(&mut self, modifier: usize, value: f64) -> bool {
        if modifier >= self.definition.modifiers.len() {
            self.invalid_override = true;
            return false;
        }
        match self.overrides.iter_mut().find(|entry| entry.0 == modifier) {
            Some(entry) => entry.1 = value,
            None => self.overrides.push((modifier, value)),
        }
        true
    }

    /// Note what the executions and magnitudes of the definition read, in the order authored.
    pub(crate) fn register_captures(&mut self) {
        let definition = Rc::clone(&self.definition);
        for execution in &definition.executions {
            for &capture in execution.required_captures() {
                self.captures.register(capture);
            }
        }
        for modifier in &definition.modifiers {
            modifier
                .magnitude
                .required_captures(|capture| self.captures.register(capture));
        }
    }

    pub(crate) fn overridden(&self, modifier: usize) -> Option<f64> {
        self.overrides
            .iter()
            .find(|entry| entry.0 == modifier)
            .map(|entry| entry.1)
    }

    /// The source's tags as they were when the spec was first applied.
    pub fn source_tags(&self) -> &[TagId] {
        match &self.source_tags {
            Some(tags) => tags,
            None => &[],
        }
    }

    pub fn captures(&self) -> &CaptureLedger {
        &self.captures
    }

    pub fn asset_tags(&self) -> impl Iterator<Item = TagId> + Clone + '_ {
        self.definition
            .asset_tags()
            .chain(self.dynamic_tags.iter().copied())
    }

    pub fn has_tag(&self, tag: TagId) -> bool {
        self.asset_tags()
            .chain(self.definition.granted_tags())
            .any(|held| held == tag)
    }
}
