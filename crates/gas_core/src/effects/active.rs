//! An effect that holds on a target, and its clocks.

use super::{DurationPolicy, EffectSpec, GrantRemoval};
use crate::attributes::Contribution;
use crate::identity::{AbilityHandle, EffectHandle};
use crate::tags::TagId;
use std::rc::Rc;

/// Slack of the period clock, so that many small steps reach a tick.
pub(crate) const TICK_EPSILON_SECONDS: f64 = 1e-9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemovalReason {
    NaturalExpiration,
    Explicit,
    Cleanse,
    SourceRemoved,
    StackOverflow,
    Cleanup,
    GrantFailed,
}

/// Where the clocks of an active effect stand.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Clock {
    pub time_remaining: f64,
    pub turns_remaining: u32,
    pub elapsed: f64,
    pub completed_ticks: u64,
    pub period_origin: f64,
}

#[derive(Clone, Debug)]
pub struct ActiveEffect {
    pub(crate) handle: Option<EffectHandle>,
    pub(crate) spec: Rc<EffectSpec>,
    /// Arrival order; its contributions are filed under it.
    pub(crate) order: u64,
    pub(crate) stack_count: u32,
    pub(crate) contributions: Vec<Contribution>,
    pub(crate) granted_tags: Vec<TagId>,
    pub(crate) inhibited: bool,
    /// Whether its tags and contributions are on the target now.
    pub(crate) attached: bool,
    /// Held by a scope: only its holder takes it away.
    pub(crate) scoped: bool,
    pub(crate) time_remaining: f64,
    pub(crate) turns_remaining: u32,
    pub(crate) elapsed: f64,
    completed_ticks: u64,
    period_origin: f64,
    /// Whether its persistent cues are playing.
    pub(crate) cues_on: bool,
    /// Whether it has ticks it could not pay yet.
    pub(crate) behind: bool,
    /// The abilities it granted and what becomes of each when it leaves.
    pub(crate) granted_abilities: Vec<(AbilityHandle, GrantRemoval)>,
}

impl ActiveEffect {
    pub(crate) fn new(spec: Rc<EffectSpec>, order: u64, handle: Option<EffectHandle>) -> Self {
        let time_remaining = if spec.definition.policy == DurationPolicy::Duration {
            spec.duration
        } else {
            0.0
        };
        Self {
            handle,
            order,
            stack_count: spec.stack_count,
            contributions: Vec::new(),
            granted_tags: Vec::new(),
            inhibited: false,
            attached: false,
            scoped: false,
            time_remaining,
            turns_remaining: spec.turns,
            elapsed: 0.0,
            completed_ticks: 0,
            period_origin: 0.0,
            cues_on: false,
            behind: false,
            granted_abilities: Vec::new(),
            spec,
        }
    }

    pub fn handle(&self) -> Option<EffectHandle> {
        self.handle
    }

    pub fn spec(&self) -> &EffectSpec {
        &self.spec
    }

    pub fn stack_count(&self) -> u32 {
        self.stack_count
    }

    pub fn inhibited(&self) -> bool {
        self.inhibited
    }

    pub fn time_remaining(&self) -> f64 {
        self.time_remaining
    }

    pub fn elapsed(&self) -> f64 {
        self.elapsed
    }

    pub fn turns_remaining(&self) -> u32 {
        self.turns_remaining
    }

    pub fn granted_tags(&self) -> &[TagId] {
        &self.granted_tags
    }

    pub fn granted_abilities(&self) -> impl Iterator<Item = AbilityHandle> + '_ {
        self.granted_abilities.iter().map(|entry| entry.0)
    }

    pub fn contributions(&self) -> &[Contribution] {
        &self.contributions
    }

    pub fn policy(&self) -> DurationPolicy {
        self.spec.definition.policy
    }

    pub fn is_periodic(&self) -> bool {
        self.spec.period > 0.0
    }

    /// Move the clock and say how many ticks are owed now.
    pub(crate) fn advance_clock(&mut self, delta: f64) -> u64 {
        self.elapsed += delta;
        if !self.is_periodic() {
            return 0;
        }
        let since = self.elapsed - self.period_origin;
        let due = ((since + TICK_EPSILON_SECONDS) / self.spec.period).floor();
        (due.max(0.0) as u64).saturating_sub(self.completed_ticks)
    }

    pub(crate) fn clock(&self) -> Clock {
        Clock {
            time_remaining: self.time_remaining,
            turns_remaining: self.turns_remaining,
            elapsed: self.elapsed,
            completed_ticks: self.completed_ticks,
            period_origin: self.period_origin,
        }
    }

    pub(crate) fn set_clock(&mut self, clock: Clock) {
        self.time_remaining = clock.time_remaining;
        self.turns_remaining = clock.turns_remaining;
        self.elapsed = clock.elapsed;
        self.completed_ticks = clock.completed_ticks;
        self.period_origin = clock.period_origin;
    }

    pub(crate) fn consume_ticks(&mut self, count: u64) {
        self.completed_ticks += count;
    }

    pub(crate) fn restart_period(&mut self) {
        self.period_origin = self.elapsed;
        self.completed_ticks = 0;
    }
}
