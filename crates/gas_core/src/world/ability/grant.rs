//! What a world holds for the abilities of one entity.

use super::tasks::{Pending, Waiting};
use super::{Ability, AbilityDefinition, ActivationContext, CooldownRoom};
use crate::identity::{AbilityHandle, ActivationId, EffectHandle, TaskId};
use crate::signals::Actor;
use crate::tags::{TagId, TagQuery};
use std::rc::Rc;

/// Where a granted ability came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GrantSource {
    Effect(EffectHandle),
    Named(Rc<str>),
    Actor(Actor),
}

#[derive(Clone, Debug)]
pub struct GrantOptions {
    pub level: f64,
    pub input_id: Option<u32>,
    /// The action of the definition when none is named.
    pub input_action: Option<Rc<str>>,
    pub source: Option<GrantSource>,
    /// Ability tags added to this grant.
    pub dynamic_tags: Vec<TagId>,
}

impl Default for GrantOptions {
    fn default() -> Self {
        Self {
            level: 1.0,
            input_id: None,
            input_action: None,
            source: None,
            dynamic_tags: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrantError {
    /// The entity is gone or is being reset.
    Stale,
    /// Grants are switched off on this entity.
    Suppressed,
    /// The entity holds as many abilities as were declared.
    Capacity,
    /// An instance could not be built.
    Instantiation,
    /// The definition asks for what cannot be.
    Invalid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivationError {
    AlreadyActive,
    OnCooldown,
    BlockedTag,
    MissingTag,
    InsufficientResources,
    InternalError,
    PendingRemoval,
    BlockedByActiveAbility,
    BlockedExternally,
    /// Every pooled instance is running.
    CapacityExceeded,
    /// The handle names no ability.
    NotFound,
    /// The ability asks for the target of an event and the activation names none that is there.
    MissingTarget,
}

/// What a try to start a grant answered.
pub type ActivationResult = Result<ActivationId, ActivationError>;

/// Abilities that carry some tags block, cancel or require others.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagRelationship {
    /// The abilities this row is about.
    pub ability: TagQuery,
    pub blocks: TagQuery,
    pub cancels: TagQuery,
    pub requires: TagQuery,
    pub blocked_by: TagQuery,
}

/// What is known of one granted ability.
#[derive(Clone, Copy)]
pub struct AbilityReading<'a> {
    pub handle: AbilityHandle,
    pub definition: &'a Rc<AbilityDefinition>,
    pub level: f64,
    pub input_id: Option<u32>,
    pub input_action: Option<&'a str>,
    pub dynamic_tags: &'a [TagId],
    pub active_count: u32,
    pub pending_remove: bool,
    pub source: Option<&'a GrantSource>,
}

#[derive(Debug)]
pub(crate) struct Run {
    pub id: ActivationId,
    pub context: ActivationContext,
    /// What the run said about being cancelled, over what the ability says.
    pub cancelable: Option<bool>,
    /// Whether `activate` has been called for it.
    pub activated: bool,
}

pub(crate) struct Instance {
    pub ability: Rc<dyn Ability>,
    pub run: Option<Run>,
    /// Starts and ends in progress.
    pub busy: u8,
    pub used: bool,
    /// Whether the last run has paid.
    pub committed: bool,
    pub committing: bool,
    pub ending: bool,
    /// Calls into it in progress; wakes wait for them to return.
    pub calls: u8,
    pub flushing: bool,
}

impl Instance {
    pub fn new(ability: Box<dyn Ability>) -> Self {
        Self {
            ability: Rc::from(ability),
            run: None,
            busy: 0,
            used: false,
            committed: false,
            committing: false,
            ending: false,
            calls: 0,
            flushing: false,
        }
    }

    pub fn is_free(&self) -> bool {
        self.run.is_none() && self.busy == 0
    }
}

pub(crate) struct Grant {
    pub handle: AbilityHandle,
    pub definition: Rc<AbilityDefinition>,
    pub level: f64,
    pub input_id: Option<u32>,
    pub input_action: Option<Rc<str>>,
    pub source: Option<GrantSource>,
    pub dynamic_tags: Vec<TagId>,
    /// Built at the grant, so that an activation builds nothing.
    pub instances: Vec<Instance>,
    pub active: u32,
    pub pending_remove: bool,
    pub retiring: bool,
    /// Whether a passive reevaluation has already tried it.
    pub attempted: bool,
    /// A restored run stands for what a tag would start, until that tag is removed or time
    /// passes: a tag the load has yet to bring back is not a new one.
    pub restored_start: bool,
    /// What `try_activate` answered last, for a debugger alone: nothing reads it to decide,
    /// and it is not saved.
    pub last_answer: Option<ActivationResult>,
}

impl Grant {
    pub fn reading(&self) -> AbilityReading<'_> {
        AbilityReading {
            handle: self.handle,
            definition: &self.definition,
            level: self.level,
            input_id: self.input_id,
            input_action: self.input_action.as_deref(),
            dynamic_tags: &self.dynamic_tags,
            active_count: self.active,
            pending_remove: self.pending_remove,
            source: self.source.as_ref(),
        }
    }

    pub fn run_position(&self, activation: ActivationId) -> Option<usize> {
        self.instances
            .iter()
            .position(|held| held.run.as_ref().is_some_and(|run| run.id == activation))
    }
}

/// The abilities of one entity and what drives them.
pub(crate) struct Abilities {
    pub tasks: Vec<Waiting>,
    /// Tasks of any entity that listen to the notices of this one.
    pub watchers: Vec<TaskId>,
    pub wakes: Vec<Pending>,
    /// In the order they were granted.
    pub grants: Vec<Grant>,
    /// Where the cooldowns of these grants are applied.
    pub cooldown_room: CooldownRoom,
    pub held: Vec<u32>,
    /// Queries blocked from outside, with how often each was blocked.
    pub blocks: Vec<(TagQuery, u32)>,
    pub woken: Vec<AbilityHandle>,
    pub relationships: Rc<[TagRelationship]>,
    pub activations: u64,
    /// Moves when every ability is cleared.
    pub generation: u64,
    pub suspended: u32,
    pub draining: bool,
    pub reevaluating: bool,
    pub dirty: bool,
    /// Places a restore keeps for the grants it has yet to give.
    pub kept: usize,
    /// A restore is putting grants and runs back: nothing starts by itself until it is done.
    pub restoring: bool,
    /// A restore put runs back and no time has passed since: no passive is cancelled yet.
    pub unjudged: bool,
}

impl Abilities {
    /// How many grants are held or spoken for.
    pub fn taken(&self) -> usize {
        self.grants.len().saturating_add(self.kept)
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            tasks: Vec::new(),
            watchers: Vec::new(),
            wakes: Vec::new(),
            grants: Vec::with_capacity(capacity),
            cooldown_room: CooldownRoom::default(),
            held: Vec::with_capacity(capacity),
            blocks: Vec::new(),
            woken: Vec::with_capacity(capacity),
            relationships: Rc::from(Vec::new()),
            activations: 0,
            generation: 0,
            suspended: 0,
            draining: false,
            reevaluating: false,
            dirty: false,
            kept: 0,
            restoring: false,
            unjudged: false,
        }
    }

    pub fn grant(&self, handle: AbilityHandle) -> Option<&Grant> {
        self.grants.iter().find(|grant| grant.handle == handle)
    }

    pub fn grant_mut(&mut self, handle: AbilityHandle) -> Option<&mut Grant> {
        self.grants.iter_mut().find(|grant| grant.handle == handle)
    }
}
