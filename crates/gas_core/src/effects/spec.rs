//! One application of an effect: the definition with a level, who causes it,
//! and the values the caller and the captures put on it.

use super::{CaptureActor, CaptureDefinition, CaptureLedger, EffectDefinition};
use crate::identity::EntityId;
use crate::signals::{EffectContext, TargetData};
use crate::tags::TagId;
use std::rc::Rc;

#[derive(Debug)]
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
    /// Shared by the copies of a spec: it is never written once given.
    pub(crate) source_tags: Option<Rc<Vec<TagId>>>,
    pub(crate) captures: CaptureLedger,
}

impl Clone for EffectSpec {
    fn clone(&self) -> Self {
        Self {
            definition: Rc::clone(&self.definition),
            context: self.context,
            source: self.source,
            level: self.level,
            duration: self.duration,
            period: self.period,
            turns: self.turns,
            stack_count: self.stack_count,
            chain_depth: self.chain_depth,
            dynamic_tags: self.dynamic_tags.clone(),
            passed_in_tags: self.passed_in_tags.clone(),
            aimed: self.aimed.clone(),
            callers: self.callers.clone(),
            overrides: self.overrides.clone(),
            invalid_override: self.invalid_override,
            source_tags: self.source_tags.clone(),
            captures: self.captures.clone(),
        }
    }

    /// Keeps the lists this spec already has room in.
    fn clone_from(&mut self, source: &Self) {
        // Named one by one, so that a field added is not left behind.
        let Self {
            definition,
            context,
            source: from,
            level,
            duration,
            period,
            turns,
            stack_count,
            chain_depth,
            dynamic_tags,
            passed_in_tags,
            aimed,
            callers,
            overrides,
            invalid_override,
            source_tags,
            captures,
        } = source;
        self.definition.clone_from(definition);
        self.context = *context;
        self.source = *from;
        self.level = *level;
        self.duration = *duration;
        self.period = *period;
        self.turns = *turns;
        self.stack_count = *stack_count;
        self.chain_depth = *chain_depth;
        self.dynamic_tags.clone_from(dynamic_tags);
        self.passed_in_tags.clone_from(passed_in_tags);
        self.aimed.clone_from(aimed);
        self.callers.clone_from(callers);
        self.overrides.clone_from(overrides);
        self.invalid_override = *invalid_override;
        self.source_tags.clone_from(source_tags);
        self.captures.clone_from(captures);
    }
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

    /// What the executions and magnitudes of the definition read, in the order authored.
    fn each_capture(definition: &EffectDefinition, mut need: impl FnMut(CaptureDefinition)) {
        for execution in &definition.executions {
            for &capture in execution.required_captures() {
                need(capture);
            }
            for modifier in execution.scoped_modifiers() {
                if let Some(magnitude) = &modifier.magnitude {
                    magnitude.required_captures(&mut need);
                }
            }
        }
        for modifier in &definition.modifiers {
            modifier.magnitude.required_captures(&mut need);
        }
    }

    /// Whether the ledger has something to be written: a capture not noted, or a snapshot of
    /// `actor` not taken.
    pub(crate) fn has_captures_due(&self, actor: CaptureActor) -> bool {
        let mut unnoted = false;
        Self::each_capture(&self.definition, |capture| {
            unnoted |= !self.captures.holds(capture);
        });
        unnoted || self.captures.is_due(actor)
    }

    /// Note what the definition reads.
    pub(crate) fn register_captures(&mut self) {
        let definition = Rc::clone(&self.definition);
        Self::each_capture(&definition, |capture| self.captures.register(capture));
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
