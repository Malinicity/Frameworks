//! Runs that leave with a record and go on from it: what a wait has seen so far, which runs can
//! be written and how one is put back without starting it again.

use super::grant::{Instance, Run};
use super::tasks::Kind;
use super::{TaskError, Wait};
use crate::identity::{AbilityHandle, ActivationId, EntityId, TaskId};
use crate::world::World;
use std::rc::Rc;

/// How far a wait has come.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WaitProgress {
    /// Seconds of the entity's time since it started.
    pub elapsed: f64,
    /// The repetitions of a `Wait::Repeat` already told, or the ends that reached a
    /// `Wait::Sync`.
    pub count: u32,
}

impl World {
    /// How far `task` has come, while it is one of the world's own waits and still goes on.
    pub fn wait_progress(&self, task: TaskId) -> Option<WaitProgress> {
        match self.task(task)?.kind {
            Kind::Wait { elapsed, count, .. } => Some(WaitProgress { elapsed, count }),
            Kind::Custom(_) | Kind::Group { .. } => None,
        }
    }

    pub(crate) fn resume_wait(
        &mut self,
        handle: AbilityHandle,
        index: usize,
        activation: Option<ActivationId>,
        wait: Wait,
        progress: WaitProgress,
    ) -> Result<TaskId, TaskError> {
        let kind = Kind::Wait {
            wait,
            elapsed: progress.elapsed.max(0.0),
            count: progress.count,
        };
        let id = self.register(handle, index, activation, kind)?;
        self.ask_at_start(id);
        Ok(id)
    }

    /// The instance of a run that stands still: it has been activated and nothing is being done
    /// with it, so that what it writes is whole.
    pub(crate) fn settled_run(&self, handle: AbilityHandle, index: usize) -> Option<&Instance> {
        let held = self.entity(handle.entity())?;
        let instance = held.abilities.grant(handle)?.instances.get(index)?;
        let run = instance.run.as_ref()?;
        let waking = held.abilities.wakes.iter().any(|pending| {
            pending.handle == handle && pending.index == index && pending.activation == Some(run.id)
        });
        let still = run.activated
            && instance.busy == 0
            && instance.calls == 0
            && !instance.flushing
            && !instance.committing
            && !waking;
        still.then_some(instance)
    }

    /// Numbers for `count` runs that come back. The first is returned; the rest follow it.
    pub(crate) fn reserve_activations(&mut self, entity: EntityId, count: usize) -> u64 {
        let Some(held) = self.entity_mut(entity) else {
            return 0;
        };
        let first = held.abilities.activations + 1;
        held.abilities.activations += count as u64;
        first
    }

    /// Put a run on an instance that was kept for it, without activating anything. The owner
    /// holds the tags of the ability again.
    pub(crate) fn attach_run(
        &mut self,
        handle: AbilityHandle,
        index: usize,
        run: Run,
        committed: bool,
    ) {
        let Some(grant) = self.grant_mut(handle) else {
            return;
        };
        let definition = Rc::clone(&grant.definition);
        let Some(instance) = grant.instances.get_mut(index) else {
            return;
        };
        instance.busy = instance.busy.saturating_sub(1);
        instance.used = true;
        instance.committed = committed;
        instance.run = Some(run);
        grant.active += 1;
        if grant.active == 1 {
            self.change_owned_tags(handle.entity(), &definition.activation_owned_tags, true);
        }
    }

    /// Tell a run that came back to arm its waits again.
    pub(crate) fn call_restored(
        &mut self,
        handle: AbilityHandle,
        index: usize,
        activation: ActivationId,
    ) {
        if self.is_activation_current(handle, activation) {
            self.call_instance(handle, index, |ability, cx| ability.restored(cx));
        }
    }
}
