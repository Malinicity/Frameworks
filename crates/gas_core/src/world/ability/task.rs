//! What a run can wait for, and what it is told when a wait is over.

use super::{CancelReason, CommitResult};
use crate::effects::{EffectQuery, EffectSpec, RemovalReason};
use crate::identity::{AbilityHandle, AttributeId, EffectHandle, EntityId, PredictionKey, TaskId};
use crate::signals::EventData;
use crate::signals::TargetData;
use crate::tags::{TagId, TagQuery};
use crate::world::World;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparison {
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Equal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    AtOrBelow,
    AtOrAbove,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Pressed,
    Released,
}

/// Which input a wait listens to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputKey {
    /// The slot and the action of the waiting ability.
    Own,
    Slot(u32),
    Action(Rc<str>),
}

/// The ability a wait watches.
#[derive(Clone, Debug)]
pub enum Which {
    One(AbilityHandle),
    Tagged(Rc<TagQuery>),
}

/// The effect whose removal is waited for.
#[derive(Clone, Debug)]
pub enum Removal {
    One(EffectHandle),
    Matching(Rc<EffectQuery>),
}

/// What `Wait::Until` asks of the watched entity.
pub type Condition = Rc<dyn Fn(&World, EntityId) -> bool>;

/// Which ends a sync point waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncNeeds {
    Server,
    Client,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncSide {
    Server,
    Client,
}

/// The waits the world knows how to answer. `on` is the entity watched, the
/// waiting one when absent.
#[derive(Clone)]
pub enum Wait {
    /// Seconds of the entity's time.
    Delay(f64),
    /// Every `interval` seconds, `times` over, or without end when zero.
    Repeat {
        interval: f64,
        times: u32,
    },
    /// A condition asked at every update; given up after some seconds when
    /// that is above zero.
    Until {
        condition: Condition,
        give_up_after: f64,
    },
    /// Only `World::complete` ends it.
    External,
    /// Until the ends named reach this point. The authority's answer to
    /// `key` counts as the server's arrival; a refusal cancels the wait.
    Sync {
        needs: SyncNeeds,
        /// Succeed anyway after some seconds, when that is above zero.
        give_up_after: f64,
        key: Option<PredictionKey>,
    },
    /// An aim submitted for this run.
    TargetData,
    Input {
        input: InputKey,
        edge: Edge,
    },
    ConfirmCancel {
        confirm: Option<u32>,
        cancel: Option<u32>,
    },
    Event {
        tag: TagId,
        once: bool,
        /// Only that tag, not the ones under it.
        exact: bool,
        from: Option<EntityId>,
    },
    TagAdded {
        tag: TagId,
        on: Option<EntityId>,
    },
    /// Until neither the tag nor one under it is held.
    TagRemoved {
        tag: TagId,
        on: Option<EntityId>,
    },
    TagCount {
        tag: TagId,
        on: Option<EntityId>,
    },
    TagQuery {
        query: Rc<TagQuery>,
        desired: bool,
        on: Option<EntityId>,
    },
    Attribute {
        attribute: AttributeId,
        on: Option<EntityId>,
    },
    AttributeThreshold {
        attribute: AttributeId,
        comparison: Comparison,
        value: f64,
        /// Wake at once when it already holds.
        immediately: bool,
    },
    AttributeRatio {
        of: AttributeId,
        over: AttributeId,
        direction: Direction,
        ratio: f64,
    },
    Activated {
        which: Which,
        on: Option<EntityId>,
    },
    Ended {
        which: Which,
        on: Option<EntityId>,
    },
    Committed {
        handle: Option<AbilityHandle>,
        on: Option<EntityId>,
    },
    EffectAppliedToTarget {
        query: Option<Rc<EffectQuery>>,
    },
    EffectBlockedByImmunity {
        on: Option<EntityId>,
    },
    EffectApplied {
        query: Option<Rc<EffectQuery>>,
        on: Option<EntityId>,
        /// Periodic executions count too.
        periodic: bool,
        once: bool,
    },
    EffectRemoved {
        which: Removal,
        on: Option<EntityId>,
    },
    StackChanged {
        effect: EffectHandle,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupMode {
    All,
    Any,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskError {
    /// The run that would wait is over.
    Ended,
    /// The entity holds as many tasks as were declared.
    CapacityExceeded,
    /// No such task waits.
    Unknown,
    /// A group needs tasks of the same run that no other group holds.
    Members,
}

/// What a wait saw.
#[derive(Clone, Debug)]
pub enum Payload {
    None,
    /// Which repetition, from zero.
    Repeated(u32),
    /// True for a confirmation.
    Confirmed(bool),
    Event(Rc<EventData>),
    Tag(TagId),
    Count(u32),
    Attribute {
        old: f64,
        new: f64,
        spec: Option<Rc<EffectSpec>>,
    },
    Value(f64),
    /// A sync point was passed, or given up on.
    Synced {
        timed_out: bool,
    },
    Ability(AbilityHandle),
    AbilityEnded {
        handle: AbilityHandle,
        cancelled: bool,
        reason: CancelReason,
    },
    Commit(Rc<CommitResult>),
    AppliedToTarget {
        target: EntityId,
        spec: Rc<EffectSpec>,
    },
    Effect(Rc<EffectSpec>),
    Immune,
    Target(Rc<TargetData>),
    EffectRemoved {
        handle: EffectHandle,
        reason: RemovalReason,
    },
    Stacks {
        before: u32,
        after: u32,
    },
    /// The first member of an `Any` group to succeed, and what it saw.
    Winner {
        index: usize,
        payload: Box<Payload>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It saw something and keeps waiting.
    Progress,
    Succeeded,
    Cancelled(CancelReason),
}

/// One thing a run is told about one of its tasks.
#[derive(Clone, Debug)]
pub struct Wake {
    pub task: TaskId,
    pub outcome: Outcome,
    pub payload: Payload,
}

/// What a task of the game's answers when asked how it goes.
#[derive(Clone, Debug)]
pub enum TaskStep {
    Pending,
    Succeeded(Payload),
    Cancelled(CancelReason),
}

/// A task only the game knows how to do, such as moving a body.
pub trait Task {
    fn start(&self, cx: &mut TaskCx<'_>) -> TaskStep;

    fn advance(&self, _cx: &mut TaskCx<'_>, _delta: f64) -> TaskStep {
        TaskStep::Pending
    }

    /// Stop: it was cancelled, or its run ended.
    fn cancel(&self, _cx: &mut TaskCx<'_>) {}
}

/// One call into a task.
pub struct TaskCx<'a> {
    pub world: &'a mut World,
    pub(crate) task: TaskId,
    pub(crate) handle: AbilityHandle,
}

impl TaskCx<'_> {
    pub fn task(&self) -> TaskId {
        self.task
    }

    pub fn handle(&self) -> AbilityHandle {
        self.handle
    }

    pub fn entity(&self) -> EntityId {
        self.handle.entity()
    }
}
