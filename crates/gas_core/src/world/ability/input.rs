//! Presses and releases, by numbered slot and by named action.

use super::tasks::{Kind, Waiting};
use super::watch::{Hit, once};
use super::{
    AbilityCx, ActivationContext, Edge, InputKey, InstancingPolicy, Payload, RemovalPolicy, Wait,
    grant::Grant,
};
use crate::identity::{AbilityHandle, EntityId};
use crate::world::{Notice, World};

/// What a press or a release is aimed at.
#[derive(Clone, Copy)]
enum Aim<'a> {
    Slot(u32),
    Action(&'a str),
}

impl Aim<'_> {
    fn picks(self, grant: &Grant) -> bool {
        match self {
            Aim::Slot(input) => grant.input_id == Some(input),
            Aim::Action(action) => grant.input_action.as_deref() == Some(action),
        }
    }
}

impl World {
    pub fn press(&mut self, entity: EntityId, input: u32) {
        if let Some(held) = self.entity_mut(entity)
            && !held.abilities.held.contains(&input)
        {
            held.abilities.held.push(input);
        }
        self.tell_input(entity, Some(input), None, Edge::Pressed);
        self.each_aimed(entity, Aim::Slot(input), Self::press_one);
    }

    pub fn release(&mut self, entity: EntityId, input: u32) {
        if let Some(held) = self.entity_mut(entity) {
            held.abilities.held.retain(|&held| held != input);
        }
        self.tell_input(entity, Some(input), None, Edge::Released);
        self.each_aimed(entity, Aim::Slot(input), Self::release_one);
        let Some(held) = self.accepting(entity) else {
            return;
        };
        // Releasing the generic slots decides for whoever is asking.
        if held.confirm_input == Some(input) {
            self.confirm(entity);
        } else if held.cancel_input == Some(input) {
            self.cancel_input(entity);
        }
    }

    /// A press or a release, by slot or by action, for the waiting tasks.
    fn tell_input(
        &mut self,
        entity: EntityId,
        slot: Option<u32>,
        action: Option<&str>,
        edge: Edge,
    ) {
        self.tell_tasks(entity, |world, task| {
            input_seen(world, task, slot, action, edge)
        });
    }

    /// A press or a release a peer sent for one grant. Only its own tasks
    /// hear it.
    pub(crate) fn remote_input(&mut self, handle: AbilityHandle, pressed: bool) {
        let Some(slot) = self.grant_ref(handle).map(|grant| grant.input_id) else {
            return;
        };
        let edge = if pressed {
            Edge::Pressed
        } else {
            Edge::Released
        };
        self.tell_tasks(handle.entity(), |world, task| {
            (task.handle == handle)
                .then(|| input_seen(world, task, slot, None, edge))
                .flatten()
        });
        if pressed {
            self.press_one(handle);
        } else {
            self.release_one(handle);
        }
    }

    /// Say yes to the tasks that ask.
    pub fn confirm(&mut self, entity: EntityId) {
        self.decide(entity, true);
    }

    /// Say no to the tasks that ask.
    pub fn cancel_input(&mut self, entity: EntityId) {
        self.decide(entity, false);
    }

    fn decide(&mut self, entity: EntityId, confirmed: bool) {
        if self.accepting(entity).is_none() {
            return;
        }
        self.emit(entity, Notice::InputDecided { confirmed });
        self.tell_decision(entity, confirmed);
    }

    pub fn press_action(&mut self, entity: EntityId, action: &str) {
        self.tell_input(entity, None, Some(action), Edge::Pressed);
        self.each_aimed(entity, Aim::Action(action), Self::press_one);
    }

    pub fn release_action(&mut self, entity: EntityId, action: &str) {
        self.tell_input(entity, None, Some(action), Edge::Released);
        self.each_aimed(entity, Aim::Action(action), Self::release_one);
    }

    /// The slots pressed and not yet released.
    pub fn held_inputs(&self, entity: EntityId) -> &[u32] {
        match self.entity(entity) {
            Some(held) => &held.abilities.held,
            None => &[],
        }
    }

    /// Reach the abilities there were when the input arrived, unless all of
    /// them are cleared meanwhile.
    fn each_aimed(&mut self, entity: EntityId, aim: Aim<'_>, act: fn(&mut Self, AbilityHandle)) {
        let Some(generation) = self.accepting(entity).map(|held| held.abilities.generation) else {
            return;
        };
        let granted = self.granted_list(entity);
        for &handle in &granted {
            if self
                .entity(entity)
                .is_none_or(|held| held.abilities.generation != generation)
            {
                break;
            }
            if self.grant_ref(handle).is_some_and(|grant| aim.picks(grant)) {
                act(self, handle);
            }
        }
        self.recycle_abilities(granted);
    }

    fn press_one(&mut self, handle: AbilityHandle) {
        let Some(grant) = self.grant_ref(handle) else {
            return;
        };
        let instancing = grant.definition.instancing_policy;
        // Asked before the running ones hear the press, so one that ends on it
        // does not start again.
        let idle = grant.instances.iter().all(|held| held.run.is_none());
        if instancing == InstancingPolicy::PerActor {
            self.call_instance(handle, 0, |ability, cx| ability.input_pressed(cx));
            return;
        }
        self.each_run(handle, |ability, cx| ability.active_input_pressed(cx));
        // A per-execution grant starts one more however many run already.
        if instancing == InstancingPolicy::PerExecution || idle {
            // The refusal is announced to the listeners.
            let _refused = self.try_activate(handle, ActivationContext::default());
        }
    }

    fn release_one(&mut self, handle: AbilityHandle) {
        let Some(grant) = self.grant_ref(handle) else {
            return;
        };
        if grant.definition.is_per_actor() {
            self.call_instance(handle, 0, |ability, cx| ability.input_released(cx));
        } else if self.ends_on_release(handle) {
            self.end_ability(handle, true);
        } else {
            self.each_run(handle, |ability, cx| ability.active_input_released(cx));
        }
    }

    /// Call into each run of an ability, the oldest first.
    fn each_run(
        &mut self,
        handle: AbilityHandle,
        call: fn(&dyn super::Ability, &mut AbilityCx<'_>),
    ) {
        let runs = self.runs_of(handle);
        for &activation in &runs {
            let index = self
                .grant_ref(handle)
                .and_then(|grant| grant.run_position(activation));
            if let Some(index) = index {
                self.call_instance(handle, index, call);
            }
        }
        self.recycle_runs(runs);
    }

    /// Give the ability a slot. False if it is gone.
    pub fn bind_ability_input(
        &mut self,
        handle: AbilityHandle,
        input: u32,
        unbind_others: bool,
    ) -> bool {
        let entity = handle.entity();
        if self.grant_ref(handle).is_none() {
            return false;
        }
        let granted = self.granted_list(entity);
        for &other in &granted {
            let bound = other == handle;
            let Some(grant) = self.grant_mut(other) else {
                continue;
            };
            if bound {
                grant.input_id = Some(input);
                self.emit(entity, Notice::AbilitySpecChanged(handle));
            } else if unbind_others && grant.input_id == Some(input) {
                grant.input_id = None;
            }
        }
        self.recycle_abilities(granted);
        true
    }

    /// Take away the abilities bound to a slot, and say how many.
    pub fn clear_abilities_with_input(&mut self, entity: EntityId, input: u32) -> usize {
        let granted = self.granted_list(entity);
        let mut taken = 0;
        for &handle in &granted {
            if self
                .grant_ref(handle)
                .is_some_and(|grant| grant.input_id == Some(input))
                && self
                    .remove_ability(handle, RemovalPolicy::CancelImmediately)
                    .is_ok()
            {
                taken += 1;
            }
        }
        self.recycle_abilities(granted);
        taken
    }
}

/// What a press or a release says to one waiting task.
fn input_seen(
    world: &World,
    task: &Waiting,
    slot: Option<u32>,
    action: Option<&str>,
    edge: Edge,
) -> Option<Hit> {
    let Kind::Wait { wait, .. } = &task.kind else {
        return None;
    };
    match wait {
        Wait::Input {
            input,
            edge: wanted,
        } if *wanted == edge => {
            let matched = match input {
                InputKey::Slot(wanted) => slot == Some(*wanted),
                InputKey::Action(wanted) => action == Some(wanted),
                InputKey::Own => world.grant_ref(task.handle).is_some_and(|grant| {
                    slot.is_some_and(|slot| grant.input_id == Some(slot))
                        || action
                            .is_some_and(|action| grant.input_action.as_deref() == Some(action))
                }),
            };
            matched.then_some((Payload::None, true))
        }
        Wait::ConfirmCancel { confirm, cancel } if edge == Edge::Pressed => {
            let slot = slot?;
            if *confirm == Some(slot) {
                once(Payload::Confirmed(true))
            } else if *cancel == Some(slot) {
                once(Payload::Confirmed(false))
            } else {
                None
            }
        }
        _ => None,
    }
}
