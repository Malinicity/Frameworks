//! The entities of a game and everything that happens to them.

mod ability;
mod actor;
mod apply;
mod chain;
mod command;
mod command_budget;
mod commit;
mod cues;
mod entity;
mod hooks;
mod inhibition;
mod live;
mod mutations;
mod notice;
mod outgoing;
mod persist;
mod predicted;
mod publish;
mod removal;
mod replicated;
mod reuse;
mod room;
mod schedule;
mod scope;
mod stack_index;
mod stacking;
pub mod standard;
mod targeting;
mod whole;

pub use ability::{
    Ability, AbilityCx, AbilityDefinition, AbilityFactory, AbilityReading, AbilitySet,
    AbilitySetEntry, AbilitySetHandles, ActivationContext, ActivationError, ActivationPolicy,
    ActivationResult, CancelReason, CommitOutcome, CommitResult, CommitStatus, Comparison,
    Condition, CooldownCut, CooldownState, Cost, CostCheck, CostEntry, CostMode, CostStatus,
    CustomCheck, CustomCost, Direction, Edge, EventTrigger, Flow, GrantError, GrantOptions,
    GrantSource, GroupMode, InputKey, InstancingPolicy, NetExecutionPolicy, NetSecurityPolicy,
    Outcome, Payload, PreparedCost, Removal, RemovalPolicy, ResolvedCost, SyncNeeds, SyncSide,
    TagRelationship, Task, TaskCx, TaskError, TaskStep, TriggerSource, Wait, WaitProgress, Wake,
    Which,
};
pub use actor::{ActorInfo, EntityReading, Stale};
pub use command::{Command, CommandKind, CommandRecord, CommandStatus, DeliveryOrder, QueueError};
pub use entity::{EntitySetup, Limits, SetSetup, SpawnError};
pub use hooks::EffectHooks;
pub use notice::{CuePhase, Listener, ListenerId, Notice};
pub use persist::{Derived, MAX_SNAPSHOT, RestoreError, SaveError};
pub use room::Room;
pub use scope::{ScopeChange, ScopeHold, ScopeRefusal, ScopeSet, holdable};
pub use whole::{WholeWrite, WholeWritten};

use crate::attributes::{AttributeError, Attributes, Mutation};
use crate::effects::{
    ActiveEffect, CaptureEntry, EffectDefinition, EffectQuery, EffectSpec, Evaluation,
    GrantRemoval, HookId,
};
use crate::identity::{
    AbilityHandle, ActivationId, DefinitionId, EffectHandle, EntityId, EntitySlots, Sequence,
    TaskId,
};
use crate::signals::{CueParams, EventData, TargetData};
use crate::tags::{TagCounts, TagId, TagTable};
use crate::values::{RandomSource, RandomStream};
use entity::Entity;
use publish::Receipts;
use removal::Purge;
use std::rc::{Rc, Weak};

pub struct WorldConfig {
    pub limits: Limits,
    pub table: TagTable,
    pub random: Box<dyn RandomSource>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigError {
    NoEntities,
    /// The library has made as many worlds as it can tell apart.
    IssuerExhausted,
}

/// Storage lent to the work in progress, so that warmed work allocates
/// nothing.
#[derive(Default)]
struct Scratch {
    listeners: Vec<Vec<Rc<dyn Listener>>>,
    mutations: Vec<Vec<Mutation>>,
    receipts: Vec<Receipts>,
    handles: Vec<Vec<EffectHandle>>,
    evaluations: Vec<Evaluation>,
    abilities: Vec<Vec<AbilityHandle>>,
    runs: Vec<Vec<ActivationId>>,
    tasks: Vec<Vec<TaskId>>,
    demand: Vec<Vec<(usize, usize)>>,
    journals: Vec<crate::attributes::WriteJournal>,
    totals: Vec<Vec<(crate::identity::AttributeId, f64)>>,
    positions: Vec<Vec<u16>>,
    /// Room to price costs for a caller that keeps nothing of the price.
    entries: Vec<Vec<CostEntry>>,
    probes: Vec<Rc<EffectDefinition>>,
    /// The costs of the game's own that a commit has prepared.
    prepared: Vec<Vec<ability::Prepared>>,
    /// The lists of granted tags of effects that left, for effects to come.
    granted: Vec<Vec<TagId>>,
    /// The lists of modifications of effects that left, for effects to come.
    contributions: Vec<Vec<crate::attributes::Contribution>>,
    followed: Vec<Vec<live::Binding>>,
    debtors: Vec<usize>,
    tags: Vec<Vec<TagId>>,
    /// The specs effects were applied with, for the applications to come.
    specs: reuse::Shared<EffectSpec>,
    /// The tags of a source and the captures a spec is prepared with.
    source_tags: reuse::Shared<Vec<TagId>>,
    captures: reuse::Shared<Vec<CaptureEntry>>,
    events: reuse::Shared<EventData>,
    cue_params: reuse::Shared<CueParams>,
    /// What each target of an aim is told of it.
    aims: reuse::Shared<TargetData>,
    /// What the winner of a group saw.
    winners: reuse::Shared<Payload>,
    /// The members of groups that are over.
    members: Vec<Vec<ability::Member>>,
    /// What applications make ready to grant, and the lists of their instances.
    grants: Vec<Vec<ability::PreparedGrant>>,
    instances: Vec<Vec<ability::Instance>>,
    /// The lists of what effects that left had granted.
    given: Vec<Vec<(AbilityHandle, GrantRemoval)>>,
    /// The lists of the tasks of a run that ends.
    stopped: Vec<Vec<ability::Waiting>>,
    /// The lists of the effects an application takes off.
    purged: Vec<Vec<(usize, ActiveEffect)>>,
    spec_lists: Vec<Vec<Rc<EffectSpec>>>,
    actives: Vec<Vec<ActiveEffect>>,
    deltas: Vec<Vec<(TagId, i64)>>,
}

/// What a debugging session turns off. Nothing is cleared: turning a switch back
/// on leaves every entity waiting exactly as long as it was going to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Debug {
    pub ignore_costs: bool,
    pub ignore_cooldowns: bool,
}

/// A piece of storage from a pool, or a new one.
pub(crate) fn lend<T: Default>(pool: &mut Vec<T>) -> T {
    let mut lent = T::default();
    if let Some(spare) = pool.pop() {
        lent = spare;
    }
    lent
}

pub struct World {
    limits: Limits,
    table: TagTable,
    random: Box<dyn RandomSource>,
    slots: EntitySlots,
    entities: Vec<Option<Box<Entity>>>,
    definitions: Vec<Rc<EffectDefinition>>,
    ability_definitions: Vec<Rc<AbilityDefinition>>,
    /// The one instance of each definition whose ability keeps nothing.
    stateless: Vec<(Weak<AbilityDefinition>, Rc<dyn Ability>)>,
    hooks: Vec<(HookId, Rc<dyn EffectHooks>)>,
    bindings: Vec<live::Binding>,
    budget: schedule::FrameBudget,
    command_budget: command_budget::CommandBudget,
    listener_ids: Sequence,
    scratch: Scratch,
    /// The bounded room of the answers a caller may keep.
    answers: ability::Answers,
    debug: Debug,
}

impl World {
    pub fn new(config: WorldConfig) -> Result<Self, ConfigError> {
        if config.limits.entities == 0 {
            return Err(ConfigError::NoEntities);
        }
        let entities = config.limits.entities as usize;
        Ok(Self {
            slots: EntitySlots::with_capacity(config.limits.entities)
                .ok_or(ConfigError::IssuerExhausted)?,
            entities: std::iter::repeat_with(|| None).take(entities).collect(),
            limits: config.limits,
            table: config.table,
            random: config.random,
            definitions: Vec::new(),
            ability_definitions: Vec::new(),
            stateless: Vec::new(),
            hooks: Vec::new(),
            bindings: Vec::new(),
            budget: schedule::FrameBudget::default(),
            command_budget: command_budget::CommandBudget::default(),
            listener_ids: Sequence::default(),
            scratch: Scratch::default(),
            answers: ability::Answers::new(),
            debug: Debug::default(),
        })
    }

    /// The switches of a debugging session.
    pub fn debug(&self) -> Debug {
        self.debug
    }

    pub fn set_debug(&mut self, debug: Debug) {
        self.debug = debug;
    }

    pub fn table(&self) -> &TagTable {
        &self.table
    }

    /// The stream the world rolls on, when its source has one: a game seeds it, keeps its
    /// state in its save and puts it back. It is the world's: no record of an entity holds it.
    pub fn random_stream(&mut self) -> Option<&mut RandomStream> {
        self.random.stream()
    }

    fn entity(&self, id: EntityId) -> Option<&Entity> {
        if !self.slots.contains(id) {
            return None;
        }
        self.entities.get(id.slot() as usize)?.as_deref()
    }

    fn entity_mut(&mut self, id: EntityId) -> Option<&mut Entity> {
        if !self.slots.contains(id) {
            return None;
        }
        self.entities.get_mut(id.slot() as usize)?.as_deref_mut()
    }

    pub fn spawn(&mut self, setup: &EntitySetup) -> Result<EntityId, SpawnError> {
        let id = self.slots.allocate().ok_or(SpawnError::Full)?;
        match self.build(id, setup) {
            Ok(built) => {
                if let Some(slot) = self.entities.get_mut(id.slot() as usize) {
                    *slot = Some(Box::new(built));
                }
                Ok(id)
            }
            Err(error) => {
                self.slots.release(id);
                Err(error)
            }
        }
    }

    fn build(&self, id: EntityId, setup: &EntitySetup) -> Result<Entity, SpawnError> {
        let mut built = Entity::new(id, &self.limits);
        built.suppress_grants = setup.suppress_ability_grants;
        built.confirm_input = setup.confirm_input;
        built.cancel_input = setup.cancel_input;
        built.abilities.relationships = Rc::clone(&setup.relationships);
        built.attributes.set_profile(setup.profile);
        for set in &setup.sets {
            let mut refused = None;
            built
                .attributes
                .adopt(&set.definition, |attribute| refused = Some(attribute))
                .map_err(|_| SpawnError::Capacity)?;
            if let Some(attribute) = refused {
                return Err(SpawnError::NotFinite(attribute));
            }
            if let Some(rules) = &set.execute {
                built.rules.push((set.definition.name, Rc::clone(rules)));
            }
        }
        built
            .attributes
            .initialize(|_, _| {})
            .map_err(|error: AttributeError| match error {
                AttributeError::Full => SpawnError::Capacity,
                _ => SpawnError::Unsettled(error),
            })?;
        for &tag in &setup.tags {
            if built.tags.add(&self.table, tag) == crate::tags::TagChange::Refused {
                return Err(SpawnError::Capacity);
            }
        }
        Ok(built)
    }

    pub fn contains(&self, id: EntityId) -> bool {
        self.entity(id).is_some()
    }

    pub fn tags(&self, id: EntityId) -> Option<&TagCounts> {
        self.entity(id).map(|held| &held.tags)
    }

    pub fn attributes(&self, id: EntityId) -> Option<&Attributes> {
        self.entity(id).map(|held| &held.attributes)
    }

    pub fn effects(&self, id: EntityId) -> &[ActiveEffect] {
        match self.entity(id) {
            Some(held) => &held.effects,
            None => &[],
        }
    }

    pub fn effect(&self, handle: EffectHandle) -> Option<&ActiveEffect> {
        self.entity(handle.entity())?.effect(handle)
    }

    fn effect_mut(&mut self, handle: EffectHandle) -> Option<&mut ActiveEffect> {
        self.entity_mut(handle.entity())?.effect_mut(handle)
    }

    /// Fill `into` with the handles a query picks, and say how many it picks.
    pub fn query(&self, id: EntityId, query: &EffectQuery, into: &mut [EffectHandle]) -> usize {
        let Some(held) = self.entity(id) else {
            return 0;
        };
        let mut count = 0;
        for active in &held.effects {
            let subject = crate::effects::Subject {
                spec: active.spec(),
                granted: active.granted_tags(),
                inhibited: Some(active.inhibited()),
            };
            if let Some(handle) = active.handle()
                && query.matches(&self.table, &subject, &held.tags)
            {
                if let Some(slot) = into.get_mut(count) {
                    *slot = handle;
                }
                count += 1;
            }
        }
        count
    }

    /// Make a definition known by its id, for effects that name each other.
    pub fn define(&mut self, definition: Rc<EffectDefinition>) {
        if definition.id.is_some() {
            self.definitions.retain(|held| held.id != definition.id);
        }
        self.definitions.push(definition);
    }

    pub(crate) fn definition(&self, id: DefinitionId) -> Option<Rc<EffectDefinition>> {
        self.definitions
            .iter()
            .find(|held| held.id == Some(id))
            .map(Rc::clone)
    }

    fn handle_list(&mut self) -> Vec<EffectHandle> {
        lend(&mut self.scratch.handles)
    }

    fn recycle(&mut self, mut list: Vec<EffectHandle>) {
        list.clear();
        self.scratch.handles.push(list);
    }

    fn evaluation(&mut self) -> Evaluation {
        lend(&mut self.scratch.evaluations)
    }

    fn recycle_evaluation(&mut self, evaluation: Evaluation) {
        self.scratch.evaluations.push(evaluation);
    }

    /// A journal of writes for one commit, lent for the length of it: the one that is back is
    /// reset, so no commit that follows sees what an earlier one wrote.
    fn journal(&mut self) -> crate::attributes::WriteJournal {
        match self.scratch.journals.pop() {
            Some(spare) => spare,
            None => {
                crate::attributes::WriteJournal::with_capacity(usize::from(self.limits.attributes))
            }
        }
    }

    fn recycle_journal(&mut self, mut journal: crate::attributes::WriteJournal) {
        journal.reset_for_reuse();
        self.scratch.journals.push(journal);
    }
}
