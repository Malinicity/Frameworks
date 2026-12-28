//! Whether an ability may start, and starting it.

use super::{
    ActivationContext, ActivationError, ActivationResult, CostStatus, Flow, InstancingPolicy,
    ResolvedCost,
    grant::{Grant, Run},
};
use crate::identity::{AbilityHandle, ActivationId, EntityId};
use crate::signals::EventData;
use crate::tags::{TagId, TagQuery};
use crate::world::{Notice, World};
use std::rc::Rc;

impl World {
    /// Whether `handle` could start now.
    pub fn can_activate(&mut self, handle: AbilityHandle) -> Result<(), ActivationError> {
        let held = self
            .entity(handle.entity())
            .ok_or(ActivationError::NotFound)?;
        let grant = held
            .abilities
            .grant(handle)
            .ok_or(ActivationError::NotFound)?;
        let definition = &grant.definition;
        if grant.pending_remove {
            return Err(ActivationError::PendingRemoval);
        }
        if self.is_ability_blocked(handle) {
            return Err(ActivationError::BlockedExternally);
        }
        if definition.is_per_actor()
            && grant.instances.first().is_some_and(|instance| {
                instance.busy > 0 || (instance.run.is_some() && !definition.retrigger_while_active)
            })
        {
            return Err(ActivationError::AlreadyActive);
        }
        if definition.activation_blocked.matches_configured(&held.tags) {
            return Err(ActivationError::BlockedTag);
        }
        if self.gated_by_cooldown(handle) {
            return Err(ActivationError::OnCooldown);
        }
        self.tags_permit(handle)?;
        self.affordable(handle)
    }

    fn affordable(&mut self, handle: AbilityHandle) -> Result<(), ActivationError> {
        let grant = self.grant_ref(handle).ok_or(ActivationError::NotFound)?;
        if grant.definition.costs.is_empty() {
            return Ok(());
        }
        let level = grant.level;
        let definition = Rc::clone(&grant.definition);
        match self.cost_status(handle.entity(), &definition.costs, level) {
            CostStatus::Ok => Ok(()),
            CostStatus::Insufficient => Err(ActivationError::InsufficientResources),
            _ => Err(ActivationError::InternalError),
        }
    }

    /// The price of an ability now, taking nothing. It is written in room of the world: while
    /// `Limits::receipts` of them are held, this answers `CostStatus::CapacityExceeded`.
    pub fn preview_cost(&mut self, handle: AbilityHandle) -> Rc<ResolvedCost> {
        let Some(grant) = self.grant_ref(handle) else {
            return Rc::new(ResolvedCost {
                status: CostStatus::InvalidDefinition,
                ..ResolvedCost::default()
            });
        };
        let level = grant.level;
        let definition = Rc::clone(&grant.definition);
        let answers = &mut self.answers;
        let Some(mut slot) = answers.previews.take(&answers.blank) else {
            return answers.previews.refusal();
        };
        let Some(answer) = Rc::get_mut(&mut slot.answer) else {
            return self.answers.previews.refusal();
        };
        *answer = self.resolve_costs(handle.entity(), &definition.costs, level, &mut slot.room);
        let told = Rc::clone(&slot.answer);
        self.answers.previews.put(slot);
        told
    }

    /// Judge the tags of whoever sent the event that would start it.
    fn source_gate(&self, grant: &Grant, event: &EventData) -> Result<(), ActivationError> {
        let mut carried: &[TagId] = &[];
        if let Some(tags) = &event.instigator_tags {
            carried = tags;
        }
        let matches = |query: &TagQuery| query.matches_tags(&self.table, carried);
        let definition = &grant.definition;
        if !definition.source_blocked.is_empty() && matches(&definition.source_blocked) {
            return Err(ActivationError::BlockedTag);
        }
        if !definition.source_required.is_empty() && !matches(&definition.source_required) {
            return Err(ActivationError::MissingTag);
        }
        Ok(())
    }

    pub fn try_activate(
        &mut self,
        handle: AbilityHandle,
        context: ActivationContext,
    ) -> Result<ActivationId, ActivationError> {
        let entity = handle.entity();
        if self.accepting(entity).is_none() {
            return Err(ActivationError::NotFound);
        }
        let mut verdict = self.can_activate(handle);
        if verdict.is_ok()
            && self
                .grant_ref(handle)
                .is_some_and(|grant| grant.definition.requires_event_target)
            && !context
                .event
                .as_ref()
                .and_then(|event| event.target)
                .is_some_and(|id| self.accepting(id).is_some())
        {
            verdict = Err(ActivationError::MissingTarget);
        }
        if let (Ok(()), Some(event), Some(grant)) =
            (verdict, &context.event, self.grant_ref(handle))
        {
            verdict = self.source_gate(grant, event);
        }
        if let Err(error) = verdict {
            self.keep_answer(handle, Err(error));
            if error != ActivationError::NotFound {
                self.emit(entity, Notice::ActivationFailed { handle, error });
            }
            return Err(error);
        }
        self.restart(handle)?;
        let index = self
            .take_instance(handle)
            .inspect_err(|&error| self.keep_answer(handle, Err(error)))?;
        self.start(handle, index, context)
    }

    /// Kept on the grant for a debugger, before anyone is told: what a listener or the run
    /// tries in turn is the newer answer.
    fn keep_answer(&mut self, handle: AbilityHandle, answer: ActivationResult) {
        if let Some(grant) = self.grant_mut(handle) {
            grant.last_answer = Some(answer);
        }
    }

    /// End the running instance of an ability that starts over.
    fn restart(&mut self, handle: AbilityHandle) -> Result<(), ActivationError> {
        let Some(grant) = self.grant_ref(handle) else {
            return Err(ActivationError::NotFound);
        };
        if !grant.definition.is_per_actor() || !grant.definition.retrigger_while_active {
            return Ok(());
        }
        let Some(running) = grant
            .instances
            .first()
            .and_then(|instance| instance.run.as_ref())
            .map(|run| run.id)
        else {
            return Ok(());
        };
        self.finish(handle, running, false, super::CancelReason::Ended);
        let grant = self
            .grant_ref(handle)
            .filter(|grant| !grant.pending_remove)
            .ok_or(ActivationError::NotFound)?;
        if grant.instances.first().is_some_and(|held| held.is_free()) {
            Ok(())
        } else {
            Err(ActivationError::AlreadyActive)
        }
    }

    /// The instance the next run uses, made fresh if it ran before.
    fn take_instance(&mut self, handle: AbilityHandle) -> Result<usize, ActivationError> {
        let grant = self.grant_mut(handle).ok_or(ActivationError::NotFound)?;
        if grant.definition.instancing_policy == InstancingPolicy::PerActor {
            return match grant.instances.first() {
                Some(instance) if instance.is_free() => Ok(0),
                _ => Err(ActivationError::InternalError),
            };
        }
        for (index, instance) in grant.instances.iter_mut().enumerate() {
            if !instance.is_free() {
                continue;
            }
            // One that keeps nothing has nothing to renew, and is shared.
            if instance.ability.is_stateless() {
                return Ok(index);
            }
            // An instance still on the stack is not free to be renewed.
            let Some(ability) = Rc::get_mut(&mut instance.ability) else {
                continue;
            };
            if instance.used {
                ability.renew();
            }
            return Ok(index);
        }
        Err(ActivationError::CapacityExceeded)
    }

    fn start(
        &mut self,
        handle: AbilityHandle,
        index: usize,
        context: ActivationContext,
    ) -> Result<ActivationId, ActivationError> {
        let entity = handle.entity();
        let held = self.entity_mut(entity).ok_or(ActivationError::NotFound)?;
        held.abilities.activations += 1;
        let activation = ActivationId::new(held.abilities.activations);
        let grant = held
            .abilities
            .grant_mut(handle)
            .ok_or(ActivationError::NotFound)?;
        let definition = Rc::clone(&grant.definition);
        let instance = grant
            .instances
            .get_mut(index)
            .ok_or(ActivationError::InternalError)?;
        instance.run = Some(Run {
            id: activation,
            context,
            cancelable: None,
            activated: false,
        });
        instance.busy += 1;
        instance.used = true;
        instance.committed = false;
        grant.active += 1;
        if grant.active == 1 {
            self.change_owned_tags(entity, &definition.activation_owned_tags, true);
        }
        if self.is_activation_current(handle, activation) {
            self.request_reevaluation(entity);
        }
        if self.is_activation_current(handle, activation) {
            self.cancel_conflicting(handle);
        }
        self.settle_instance(handle, index);
        self.keep_answer(handle, Ok(activation));
        if self.is_activation_current(handle, activation) {
            self.emit(entity, Notice::AbilityActivated { handle, activation });
        }
        if self.is_activation_current(handle, activation) {
            self.execute(
                handle,
                index,
                activation,
                definition.auto_end_on_activate_return,
            );
        }
        Ok(activation)
    }

    /// A start or an end of an instance is over.
    pub(crate) fn settle_instance(&mut self, handle: AbilityHandle, index: usize) {
        if let Some(instance) = self
            .grant_mut(handle)
            .and_then(|grant| grant.instances.get_mut(index))
        {
            instance.busy = instance.busy.saturating_sub(1);
        }
    }

    fn execute(
        &mut self,
        handle: AbilityHandle,
        index: usize,
        activation: ActivationId,
        auto_end: bool,
    ) {
        let mut flow = Flow::Waiting;
        if let Some(run) = self
            .grant_mut(handle)
            .and_then(|grant| grant.instances.get_mut(index))
            .and_then(|instance| instance.run.as_mut())
        {
            run.activated = true;
        }
        self.invoke_instance(handle, index, |ability, cx| flow = ability.activate(cx));
        if flow == Flow::Returned && auto_end && self.is_activation_current(handle, activation) {
            self.finish(handle, activation, false, super::CancelReason::Ended);
        }
        self.flush_wakes(handle, index);
    }

    pub fn is_activation_current(&self, handle: AbilityHandle, activation: ActivationId) -> bool {
        self.grant_ref(handle)
            .is_some_and(|grant| grant.run_position(activation).is_some())
    }

    /// Whether this very instance has a run.
    pub(crate) fn is_running(
        &self,
        handle: AbilityHandle,
        ability: &Rc<dyn super::Ability>,
    ) -> bool {
        self.grant_ref(handle).is_some_and(|grant| {
            grant
                .instances
                .iter()
                .any(|held| held.run.is_some() && Rc::ptr_eq(&held.ability, ability))
        })
    }

    pub(crate) fn ends_on_release(&self, handle: AbilityHandle) -> bool {
        self.grant_ref(handle).is_some_and(|grant| {
            grant.definition.activation_policy == super::ActivationPolicy::WhileInputActive
        })
    }

    /// Start every ability whose tags `query` picks, and say how many did.
    pub fn try_activate_matching(&mut self, entity: EntityId, query: &TagQuery) -> usize {
        let granted = self.granted_list(entity);
        let mut started = 0;
        for &handle in &granted {
            if !query.is_empty()
                && self.carries(handle, query)
                && self
                    .try_activate(handle, ActivationContext::default())
                    .is_ok()
            {
                started += 1;
            }
        }
        self.recycle_abilities(granted);
        started
    }
}
