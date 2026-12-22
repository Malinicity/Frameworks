//! An effect as authored. It is shared and never changes, so what an applied
//! effect reads is what it was applied with.

use super::{Component, ExecutionCalculation};
use crate::attributes::{AttributeRef, ModifierOp};
use crate::identity::DefinitionId;
use crate::magnitudes::Magnitude;
use crate::tags::{TagId, TagQuery, TagTable};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DurationPolicy {
    /// Applies and vanishes.
    #[default]
    Instant,
    /// Holds for a number of seconds, then undoes itself.
    Duration,
    Infinite,
    /// Holds for a number of turns that the game advances.
    TurnBased,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StackingType {
    #[default]
    None,
    AggregateBySource,
    AggregateByTarget,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OnReapplication {
    #[default]
    Never,
    Restart,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StackExpiration {
    #[default]
    ClearEntireStack,
    RemoveSingleStackAndRefreshDuration,
    RefreshDuration,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PeriodInhibition {
    /// Missed ticks are gone.
    #[default]
    SkipMissedTicks,
    ExecuteImmediatelyOnUninhibit,
    ResetPeriodOnUninhibit,
}

#[derive(Clone, Debug)]
pub struct Modifier {
    pub attribute: AttributeRef,
    pub operation: ModifierOp,
    pub magnitude: Magnitude,
    pub channel: u8,
    pub source_requirements: TagQuery,
    pub target_requirements: TagQuery,
}

/// An effect another one applies.
#[derive(Clone, Debug)]
pub enum EffectLink {
    Owned(Rc<EffectDefinition>),
    /// Registered in the world, so that effects may name each other.
    Named(DefinitionId),
}

#[derive(Clone, Debug, Default)]
pub struct Stacking {
    pub kind: StackingType,
    /// Zero is no limit.
    pub limit: u32,
    pub factor_in_stack_count: bool,
    pub deny_overflow: bool,
    pub clear_on_overflow: bool,
    pub overflow: Vec<EffectLink>,
    pub duration_refresh: OnReapplication,
    pub period_reset: OnReapplication,
    pub expiration: StackExpiration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CueKind {
    OnApplication,
    OnPeriodic,
    Persistent,
}

#[derive(Clone, Debug)]
pub struct CueBinding {
    pub tag: TagId,
    pub kind: CueKind,
    /// The attribute whose change the cue measures.
    pub magnitude_attribute: Option<AttributeRef>,
    pub min_level: f64,
    pub max_level: f64,
    pub local_only: bool,
}

#[derive(Clone, Debug)]
pub struct EffectDefinition {
    /// Only a definition saved somewhere has one.
    pub id: Option<DefinitionId>,
    pub policy: DurationPolicy,
    pub duration: f64,
    pub period: f64,
    pub duration_magnitude: Option<Magnitude>,
    pub period_magnitude: Option<Magnitude>,
    pub execute_on_application: bool,
    pub period_inhibition: PeriodInhibition,
    pub turns: u32,
    pub tick_on_turn_start: bool,
    pub stacking: Stacking,
    pub cues: Vec<CueBinding>,
    pub cues_need_a_change: bool,
    pub suppress_stacking_cues: bool,
    pub executions: Vec<Rc<dyn ExecutionCalculation>>,
    pub modifiers: Vec<Modifier>,
    pub event_tags: Vec<TagId>,
    pub components: Vec<Component>,
}

impl EffectDefinition {
    pub fn new(policy: DurationPolicy) -> Self {
        Self {
            id: None,
            policy,
            duration: 0.0,
            period: 0.0,
            duration_magnitude: None,
            period_magnitude: None,
            execute_on_application: false,
            period_inhibition: PeriodInhibition::default(),
            turns: 1,
            tick_on_turn_start: true,
            stacking: Stacking::default(),
            cues: Vec::new(),
            cues_need_a_change: false,
            suppress_stacking_cues: false,
            executions: Vec::new(),
            modifiers: Vec::new(),
            event_tags: Vec::new(),
            components: Vec::new(),
        }
    }

    /// Every tag the ongoing and removal requirements name, as often as they name it.
    pub(crate) fn requirement_tags(&self, named: &mut dyn FnMut(TagId)) {
        for query in [self.ongoing_query(), self.removal_query()]
            .into_iter()
            .flatten()
        {
            query.mentioned_tags(named);
        }
    }

    /// Whether the tag requirements of this effect name `tag`.
    fn requirement_mentions(&self, tag: TagId) -> bool {
        self.ongoing_query()
            .is_some_and(|query| query.mentions(tag))
            || self
                .removal_query()
                .is_some_and(|query| query.mentions(tag))
    }

    /// Whether a change of `tag` can change what the requirements answer.
    pub fn requirement_mentions_any(&self, tag: TagId, table: &TagTable) -> bool {
        table
            .family(tag)
            .any(|member| self.requirement_mentions(member))
    }
}
