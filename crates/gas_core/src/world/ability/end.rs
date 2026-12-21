//! Ending runs: one, all of an ability, or all of an entity.

use super::{AbilityCx, CancelReason};
use crate::identity::{AbilityHandle, ActivationId, EntityId};
use crate::world::{Notice, World, lend};
use std::rc::Rc;

impl World {
    /// End one run. False if it is not going.
    pub(crate) fn finish(
        &mut self,
        handle: AbilityHandle,
        activation: ActivationId,
        cancelled: bool,
        reason: CancelReason,
    ) -> bool {
        let entity = handle.entity();
        let Some(grant) = self.grant_mut(handle) else {
            return false;
        };
        let Some(index) = grant.run_position(activation) else {
            return false;
        };
        let level = grant.level;
        let definition = Rc::clone(&grant.definition);
        let Some(instance) = grant.instances.get_mut(index) else {
            return false;
        };
        let Some(run) = instance.run.take() else {
            return false;
        };
        instance.busy += 1;
        instance.ending = true;
        let ability = Rc::clone(&instance.ability);
        grant.active = grant.active.saturating_sub(1);
        if grant.active == 0 {
            self.change_owned_tags(entity, &definition.activation_owned_tags, false);
        }
        self.cancel_instance_tasks(handle, Some(index), reason);
        self.end_run_cues(handle, Some(activation));
        self.emit(
            entity,
            Notice::AbilityEnded {
                handle,
                activation,
                cancelled,
                reason: if cancelled {
                    reason
                } else {
                    CancelReason::None
                },
            },
        );
        let mut cx = AbilityCx {
            world: self,
            handle,
            activation: Some(activation),
            level,
            context: run.context,
            instance: Rc::clone(&ability),
        };
        ability.ended(&mut cx, cancelled);
        if let Some(instance) = self
            .grant_mut(handle)
            .and_then(|grant| grant.instances.get_mut(index))
        {
            instance.ending = false;
        }
        self.settle_instance(handle, index);
        if self
            .grant_ref(handle)
            .is_some_and(|grant| grant.pending_remove && grant.active == 0)
        {
            self.retire(handle, false);
        }
        self.request_reevaluation(entity);
        true
    }

    /// End one run of an ability. False if it is not going.
    pub fn end_run(
        &mut self,
        handle: AbilityHandle,
        activation: ActivationId,
        cancelled: bool,
    ) -> bool {
        self.finish(handle, activation, cancelled, CancelReason::Ended)
    }

    /// End every run of an ability.
    pub fn end_ability(&mut self, handle: AbilityHandle, succeeded: bool) {
        let runs = self.runs_of(handle);
        for &activation in &runs {
            self.finish(handle, activation, !succeeded, CancelReason::Ended);
        }
        self.recycle_runs(runs);
    }

    /// Cancel every run of an ability, whether or not it can be cancelled.
    pub(crate) fn abort_runs(&mut self, handle: AbilityHandle, reason: CancelReason) {
        let runs = self.runs_of(handle);
        for &activation in &runs {
            self.finish(handle, activation, true, reason);
        }
        self.recycle_runs(runs);
    }

    /// The runs of an ability, the oldest first.
    pub(crate) fn runs_of(&mut self, handle: AbilityHandle) -> Vec<ActivationId> {
        let mut runs = lend(&mut self.scratch.runs);
        if let Some(grant) = self.grant_ref(handle) {
            runs.extend(
                grant
                    .instances
                    .iter()
                    .filter_map(|held| held.run.as_ref().map(|run| run.id)),
            );
        }
        runs.sort_unstable();
        runs
    }

    pub(crate) fn recycle_runs(&mut self, mut runs: Vec<ActivationId>) {
        runs.clear();
        self.scratch.runs.push(runs);
    }

    pub(crate) fn set_cancelable(
        &mut self,
        handle: AbilityHandle,
        activation: ActivationId,
        cancelable: bool,
    ) {
        if let Some(run) = self
            .grant_mut(handle)
            .and_then(|grant| {
                let index = grant.run_position(activation)?;
                grant.instances.get_mut(index)
            })
            .and_then(|instance| instance.run.as_mut())
        {
            run.cancelable = Some(cancelable);
        }
    }

    /// Whether another ability may cancel this run.
    pub(crate) fn is_cancellable(&self, handle: AbilityHandle, activation: ActivationId) -> bool {
        self.grant_ref(handle).is_some_and(|grant| {
            grant
                .run_position(activation)
                .and_then(|index| grant.instances.get(index))
                .is_some_and(|instance| {
                    let said = instance.run.as_ref().and_then(|run| run.cancelable);
                    said == Some(true) || (said.is_none() && instance.ability.can_be_cancelled())
                })
        })
    }

    pub fn cancel_all_abilities(&mut self, entity: EntityId) {
        self.abort_all(entity, CancelReason::Aborted);
    }

    pub(crate) fn abort_all(&mut self, entity: EntityId, reason: CancelReason) {
        let Some(held) = self.entity_mut(entity) else {
            return;
        };
        held.abilities.suspended += 1;
        let granted = self.granted_list(entity);
        for &handle in &granted {
            self.abort_runs(handle, reason);
        }
        self.recycle_abilities(granted);
        if let Some(held) = self.entity_mut(entity) {
            held.abilities.suspended -= 1;
        }
        if reason != CancelReason::Cleanup {
            self.request_reevaluation(entity);
        }
    }
}
