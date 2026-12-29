//! The tasks an entity is waiting on: starting, grouping, finishing and
//! waking the run that waits.

use super::{
    Ability, AbilityCx, CancelReason, Flow, GroupMode, Outcome, Payload, Task, TaskCx, TaskError,
    Wait, WaitProgress, Wake,
};
use crate::identity::{AbilityHandle, ActivationId, EntityId, TaskId};
use crate::signals::TargetData;
use crate::world::{Notice, World, lend};
use std::rc::Rc;

/// Wakes that keep raising wakes stop here, and so does a repeat that fell
/// behind.
pub(super) const MAX_WAKES: usize = 64;

pub(crate) struct Waiting {
    pub id: TaskId,
    pub handle: AbilityHandle,
    pub index: usize,
    /// The run it belongs to; none when started outside an activation.
    pub activation: Option<ActivationId>,
    pub kind: Kind,
    /// The group that holds it.
    pub group: Option<TaskId>,
}

pub(crate) enum Kind {
    Wait {
        wait: Wait,
        elapsed: f64,
        count: u32,
    },
    Custom(Rc<dyn Task>),
    Group {
        mode: GroupMode,
        members: Vec<Member>,
    },
}

#[derive(Clone, Copy)]
pub(crate) struct Member {
    pub id: TaskId,
    /// Whether it succeeded, once it is over.
    pub succeeded: Option<bool>,
}

/// A wake its instance has not been told yet.
pub(crate) struct Pending {
    pub handle: AbilityHandle,
    pub index: usize,
    pub activation: Option<ActivationId>,
    pub wake: Wake,
}

impl Waiting {
    /// The entity whose notices it listens to.
    fn watched(&self) -> Option<EntityId> {
        let Kind::Wait { wait, .. } = &self.kind else {
            return None;
        };
        let owner = self.handle.entity();
        let on = match wait {
            Wait::TagAdded { on, .. }
            | Wait::TagRemoved { on, .. }
            | Wait::TagCount { on, .. }
            | Wait::TagQuery { on, .. }
            | Wait::Attribute { on, .. }
            | Wait::Activated { on, .. }
            | Wait::Ended { on, .. }
            | Wait::Committed { on, .. }
            | Wait::EffectBlockedByImmunity { on }
            | Wait::EffectApplied { on, .. }
            | Wait::EffectRemoved { on, .. } => *on,
            Wait::AttributeThreshold { .. }
            | Wait::AttributeRatio { .. }
            | Wait::EffectAppliedToTarget { .. } => None,
            Wait::StackChanged { effect } => Some(effect.entity()),
            Wait::Event { from, .. } => return from.filter(|&from| from != owner),
            Wait::Delay(_)
            | Wait::Repeat { .. }
            | Wait::Until { .. }
            | Wait::External
            | Wait::Sync { .. }
            | Wait::TargetData
            | Wait::Input { .. }
            | Wait::ConfirmCancel { .. } => return None,
        };
        match on {
            Some(on) => Some(on),
            None => Some(owner),
        }
    }
}

impl World {
    pub(crate) fn task(&self, id: TaskId) -> Option<&Waiting> {
        self.entity(id.entity())?
            .abilities
            .tasks
            .iter()
            .find(|held| held.id == id)
    }

    pub(super) fn task_mut(&mut self, id: TaskId) -> Option<&mut Waiting> {
        self.entity_mut(id.entity())?
            .abilities
            .tasks
            .iter_mut()
            .find(|held| held.id == id)
    }

    /// Put a task on the table for the run of one instance.
    pub(super) fn register(
        &mut self,
        handle: AbilityHandle,
        index: usize,
        activation: Option<ActivationId>,
        kind: Kind,
    ) -> Result<TaskId, TaskError> {
        if activation.is_some_and(|run| !self.is_activation_current(handle, run)) {
            return Err(TaskError::Ended);
        }
        let limit = usize::from(self.limits.tasks);
        let held = self.entity_mut(handle.entity()).ok_or(TaskError::Ended)?;
        let open = held.abilities.grant(handle).is_some_and(|grant| {
            !grant.retiring && grant.instances.get(index).is_some_and(|held| !held.ending)
        });
        if !open {
            return Err(TaskError::Ended);
        }
        if held.abilities.tasks.len() >= limit {
            return Err(TaskError::CapacityExceeded);
        }
        let id = held.handles.task().ok_or(TaskError::Ended)?;
        let task = Waiting {
            id,
            handle,
            index,
            activation,
            kind,
            group: None,
        };
        let watched = task.watched();
        held.abilities.tasks.push(task);
        if let Some(watched) = watched.and_then(|watched| self.entity_mut(watched)) {
            watched.abilities.watchers.push(id);
        }
        Ok(id)
    }

    pub(crate) fn start_wait(
        &mut self,
        handle: AbilityHandle,
        index: usize,
        activation: Option<ActivationId>,
        wait: Wait,
    ) -> Result<TaskId, TaskError> {
        self.resume_wait(handle, index, activation, wait, WaitProgress::default())
    }

    pub(crate) fn start_custom(
        &mut self,
        handle: AbilityHandle,
        index: usize,
        activation: Option<ActivationId>,
        task: Rc<dyn Task>,
    ) -> Result<TaskId, TaskError> {
        let id = self.register(handle, index, activation, Kind::Custom(Rc::clone(&task)))?;
        let mut cx = TaskCx {
            world: self,
            task: id,
            handle,
        };
        let step = task.start(&mut cx);
        self.apply_step(id, step);
        Ok(id)
    }

    /// Take a task off the table, and off what it watches.
    pub(super) fn take_task(&mut self, id: TaskId) -> Option<Waiting> {
        let held = self.entity_mut(id.entity())?;
        let position = held.abilities.tasks.iter().position(|task| task.id == id)?;
        let task = held.abilities.tasks.remove(position);
        self.unwatch(&task);
        Some(task)
    }

    fn unwatch(&mut self, task: &Waiting) {
        if let Some(watched) = task.watched().and_then(|watched| self.entity_mut(watched)) {
            watched.abilities.watchers.retain(|&id| id != task.id);
        }
    }

    pub(crate) fn succeed_task(&mut self, id: TaskId, payload: Payload) {
        let Some(task) = self.take_task(id) else {
            return;
        };
        match task.group {
            Some(group) => self.member_settled(group, id, Outcome::Succeeded, payload),
            None => self.deliver(&task, Outcome::Succeeded, payload),
        }
        self.recycle_task(task);
    }

    /// Tell what a task saw without ending it. A member of a group says
    /// nothing until it is over.
    pub(crate) fn report_task(&mut self, id: TaskId, payload: Payload) {
        let Some(task) = self.task(id).filter(|task| task.group.is_none()) else {
            return;
        };
        let pending = Pending {
            handle: task.handle,
            index: task.index,
            activation: task.activation,
            wake: Wake {
                task: id,
                outcome: Outcome::Progress,
                payload,
            },
        };
        self.queue_wake(pending);
    }

    /// Stop a task. The run is told when it goes on; the members of a group
    /// stop with it.
    pub(crate) fn cancel_task(&mut self, id: TaskId, reason: CancelReason, tell: bool) {
        let Some(task) = self.take_task(id) else {
            return;
        };
        self.stop(&task, reason);
        let outcome = Outcome::Cancelled(reason);
        match task.group {
            Some(group) => self.member_settled(group, id, outcome, Payload::None),
            None if tell => self.deliver(&task, outcome, Payload::None),
            None => {}
        }
        self.recycle_task(task);
    }

    pub(super) fn stop(&mut self, task: &Waiting, reason: CancelReason) {
        match &task.kind {
            Kind::Custom(custom) => {
                let mut cx = TaskCx {
                    world: self,
                    task: task.id,
                    handle: task.handle,
                };
                custom.cancel(&mut cx);
            }
            Kind::Group { members, .. } => {
                for member in members.iter().filter(|member| member.succeeded.is_none()) {
                    self.cancel_task(member.id, reason, false);
                }
            }
            Kind::Wait { .. } => {}
        }
    }

    pub(super) fn deliver(&mut self, task: &Waiting, outcome: Outcome, payload: Payload) {
        self.queue_wake(Pending {
            handle: task.handle,
            index: task.index,
            activation: task.activation,
            wake: Wake {
                task: task.id,
                outcome,
                payload,
            },
        });
    }

    fn queue_wake(&mut self, pending: Pending) {
        let (handle, index) = (pending.handle, pending.index);
        if let Some(held) = self.entity_mut(handle.entity()) {
            held.abilities.wakes.push(pending);
            self.flush_wakes(handle, index);
        }
    }

    /// Tell an instance what woke it, unless it is inside a call: then it
    /// hears it when the call returns.
    pub(crate) fn flush_wakes(&mut self, handle: AbilityHandle, index: usize) {
        let ours = |pending: &Pending| pending.handle == handle && pending.index == index;
        let Some(held) = self.entity_mut(handle.entity()) else {
            return;
        };
        if !held.abilities.wakes.iter().any(ours) {
            return;
        }
        let Some(instance) = held
            .abilities
            .grant_mut(handle)
            .and_then(|grant| grant.instances.get_mut(index))
        else {
            return;
        };
        if instance.calls > 0 || instance.flushing {
            return;
        }
        instance.flushing = true;
        for _ in 0..MAX_WAKES {
            let Some(held) = self.entity_mut(handle.entity()) else {
                return;
            };
            let Some(position) = held.abilities.wakes.iter().position(ours) else {
                break;
            };
            let pending = held.abilities.wakes.remove(position);
            self.resume(pending);
        }
        let mut cycling = false;
        if let Some(held) = self.entity_mut(handle.entity()) {
            let before = held.abilities.wakes.len();
            held.abilities.wakes.retain(|pending| !ours(pending));
            cycling = held.abilities.wakes.len() != before;
            if let Some(instance) = held
                .abilities
                .grant_mut(handle)
                .and_then(|grant| grant.instances.get_mut(index))
            {
                instance.flushing = false;
            }
        }
        // What nobody kept of a winner is let go, with the events and specs it holds.
        self.scratch.winners.release(|seen| *seen = Payload::None);
        if cycling {
            self.emit(handle.entity(), Notice::TriggerCycle);
        }
    }

    fn resume(&mut self, pending: Pending) {
        let Pending {
            handle,
            index,
            activation,
            wake,
        } = pending;
        if activation.is_some_and(|run| !self.is_activation_current(handle, run)) {
            return;
        }
        let Some(auto_end) = self
            .grant_ref(handle)
            .map(|grant| grant.definition.auto_end_on_activate_return)
        else {
            return;
        };
        let mut flow = Flow::Waiting;
        self.invoke_instance(
            handle,
            index,
            |ability: &dyn Ability, cx: &mut AbilityCx| {
                flow = ability.resume(cx, wake);
            },
        );
        if flow == Flow::Returned
            && auto_end
            && let Some(run) = activation
        {
            self.finish(handle, run, false, CancelReason::Ended);
        }
    }

    /// Stop what one instance waits on, or all the instances of an ability.
    pub(crate) fn cancel_instance_tasks(
        &mut self,
        handle: AbilityHandle,
        index: Option<usize>,
        reason: CancelReason,
    ) {
        let entity = handle.entity();
        let ours =
            |task: &Waiting| task.handle == handle && index.is_none_or(|index| task.index == index);
        // All of them leave first, so that no group reacts to a member.
        let mut taken = lend(&mut self.scratch.stopped);
        if let Some(held) = self.entity_mut(entity) {
            let mut position = 0;
            while let Some(task) = held.abilities.tasks.get(position) {
                if ours(task) {
                    taken.push(held.abilities.tasks.remove(position));
                } else {
                    position += 1;
                }
            }
        }
        for task in &taken {
            self.unwatch(task);
        }
        for task in &taken {
            if let Kind::Custom(_) = task.kind {
                self.stop(task, reason);
            }
        }
        for task in taken.drain(..) {
            self.recycle_task(task);
        }
        self.scratch.stopped.push(taken);
    }

    /// Finish a task from outside: the answer it was waiting for.
    pub fn complete(&mut self, task: TaskId, succeeded: bool) -> Result<(), TaskError> {
        if self.task(task).is_none() {
            return Err(TaskError::Unknown);
        }
        if succeeded {
            self.succeed_task(task, Payload::None);
        } else {
            self.cancel_task(task, CancelReason::Manual, true);
        }
        Ok(())
    }

    /// Hand a run the aim it is waiting for. False if the run has ended.
    pub fn submit_target_data(
        &mut self,
        handle: AbilityHandle,
        activation: ActivationId,
        data: &Rc<TargetData>,
    ) -> bool {
        if !self.is_activation_current(handle, activation) {
            return false;
        }
        self.tell_tasks(handle.entity(), |_, task| {
            let asked = task.handle == handle && task.activation == Some(activation);
            match &task.kind {
                Kind::Wait {
                    wait: Wait::TargetData,
                    ..
                } if asked => Some((Payload::Target(Rc::clone(data)), true)),
                _ => None,
            }
        });
        true
    }
}
