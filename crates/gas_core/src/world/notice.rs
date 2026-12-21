//! What the world tells those who listen to an entity. A notice owns its
//! data, and a listener may change the world while it hears one.

use super::{ActivationError, ActorInfo, CancelReason, CommandRecord, CommitResult, World, lend};
use crate::effects::{ApplicationResult, CueKind, EffectSpec, Refusal, RemovalReason};
use crate::identity::{
    AbilityHandle, ActivationId, AttributeId, CueHandle, EffectHandle, EntityId,
};
use crate::signals::{CueParams, EventData};
use crate::tags::{TagId, TagNotice};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CuePhase {
    Execute,
    Add,
    Remove,
}

#[derive(Clone, Debug)]
pub enum Notice {
    AttributeChanged {
        attribute: AttributeId,
        old: f64,
        new: f64,
        spec: Option<Rc<EffectSpec>>,
    },
    Tag(TagNotice),
    /// An effect could not grant a tag because there is no room for it.
    TagRefused(TagId),
    EffectAdded(EffectHandle),
    EffectRemoved {
        handle: EffectHandle,
        reason: RemovalReason,
        spec: Rc<EffectSpec>,
        stacks: u32,
    },
    EffectRefreshed(EffectHandle),
    EffectExecuted {
        spec: Rc<EffectSpec>,
        handle: Option<EffectHandle>,
    },
    StackChanged {
        handle: EffectHandle,
        before: u32,
        after: u32,
    },
    StackOverflowed(EffectHandle),
    InhibitionChanged {
        handle: EffectHandle,
        inhibited: bool,
    },
    TimeChanged {
        handle: EffectHandle,
        remaining: f64,
    },
    /// Requirements kept flipping; the effect was left inhibited.
    RequirementCycle(EffectHandle),
    /// Live magnitudes kept feeding each other; the last reading stands.
    MagnitudeCycle(AttributeId),
    /// A periodic effect is behind and will pay over the next updates.
    TickBacklog {
        handle: EffectHandle,
        ticks: u64,
    },
    Refused(Refusal),
    ApplicationFinished(ApplicationResult),
    /// Told to the source of a spec another entity accepted.
    AppliedToTarget {
        target: EntityId,
        spec: Rc<EffectSpec>,
    },
    Received {
        source: Option<EntityId>,
        spec: Rc<EffectSpec>,
    },
    Cue {
        phase: CuePhase,
        tag: TagId,
        kind: CueKind,
        /// Which binding of the effect's definition.
        binding: usize,
        spec: Rc<EffectSpec>,
        handle: Option<EffectHandle>,
    },
    /// A cue somebody asked for, outside any effect.
    DirectCue {
        phase: CuePhase,
        /// Only a cue that plays until removed has one.
        handle: Option<CueHandle>,
        params: Rc<CueParams>,
    },
    GameplayEvent(Rc<EventData>),
    AbilityGranted(AbilityHandle),
    AbilityCommitted {
        handle: AbilityHandle,
        /// The run the commit was made for, when one was going.
        activation: Option<ActivationId>,
        result: Rc<CommitResult>,
    },
    AbilitySpecChanged(AbilityHandle),
    AbilityActivated {
        handle: AbilityHandle,
        activation: ActivationId,
    },
    ActivationFailed {
        handle: AbilityHandle,
        error: ActivationError,
    },
    AbilityEnded {
        handle: AbilityHandle,
        activation: ActivationId,
        cancelled: bool,
        reason: CancelReason,
    },
    ActorInfoChanged {
        old: ActorInfo,
        new: ActorInfo,
    },
    CommandSettled(CommandRecord),
    /// A generic yes or no arrived.
    InputDecided {
        confirmed: bool,
    },
    /// Abilities or their tasks kept starting and waking one another.
    TriggerCycle,
}

pub trait Listener {
    /// `entity` is the one the notice is about.
    fn notify(&self, world: &mut World, entity: EntityId, notice: &Notice);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListenerId(pub(super) u64);

impl World {
    /// Hear about an entity until `unlisten`. `None` if it is gone.
    pub fn listen(&mut self, entity: EntityId, listener: Rc<dyn Listener>) -> Option<ListenerId> {
        let id = self.listener_ids.next()?;
        self.entity_mut(entity)?.listeners.push((id, listener));
        Some(ListenerId(id))
    }

    pub fn unlisten(&mut self, entity: EntityId, listener: ListenerId) -> bool {
        let Some(held) = self.entity_mut(entity) else {
            return false;
        };
        let before = held.listeners.len();
        held.listeners.retain(|entry| entry.0 != listener.0);
        held.listeners.len() != before
    }

    /// Tell the listeners there were when this began, in their order.
    pub(super) fn emit(&mut self, entity: EntityId, notice: Notice) {
        self.tell_listeners(entity, &notice);
        if self
            .entity(entity)
            .is_some_and(|held| !held.abilities.watchers.is_empty())
        {
            self.tell_watchers(entity, &notice);
        }
    }

    fn tell_listeners(&mut self, entity: EntityId, notice: &Notice) {
        let Some(held) = self.entity(entity) else {
            return;
        };
        if held.listeners.is_empty() {
            return;
        }
        let mut hearing = lend(&mut self.scratch.listeners);
        if let Some(held) = self.entity(entity) {
            hearing.extend(held.listeners.iter().map(|entry| Rc::clone(&entry.1)));
        }
        for listener in &hearing {
            listener.notify(self, entity, notice);
        }
        hearing.clear();
        self.scratch.listeners.push(hearing);
    }
}
