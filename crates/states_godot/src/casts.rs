//! The abilities the states aim: each task waits for the run it started, a
//! state that is left cancels its own, and a restore waits for the one that
//! came back.

use crate::find;
use crate::runner::StateTreeRunner;
use gas_core::identity::{AbilityHandle, EntityId};
use gas_core::world::World;
use gas_godot::{with_world, with_world_or_later};
use godot::prelude::*;
use states_core::{CastAt, Duty, MAX_TASKS, Runs, StateId, Value};
use std::rc::Rc;

/// The grant an aim of the ability at this row is made with.
fn grant_of(world: &World, owner: EntityId, ability: u32) -> Option<AbilityHandle> {
    let definition = rpg_godot::ability_of(ability)?;
    world.first_grant(owner, &definition)
}

impl StateTreeRunner {
    /// Activate an ability on the actor the variable at `at` names now, and
    /// have the task wait for the run.
    pub(crate) fn aim(&mut self, state: StateId, task: u8, ability: u32, event: u32, at: usize) {
        let memory = self.run.as_ref().map(|run| run.memory());
        let named = memory.and_then(|memory| memory.value(at));
        let wait = memory.and_then(|memory| memory.duty_wait(state, task));
        let (Some(owner), Some(Value::Actor(Some(target))), Some(wait)) = (self.owner, named, wait)
        else {
            self.answer(state, task, false);
            return;
        };
        let place = CastAt { wait, state, task };
        let casts = Rc::clone(&self.casts);
        let done = {
            let _guard = self.base_mut();
            with_world(|world| {
                let granted = grant_of(world, owner, ability);
                let Some(handle) = granted.filter(|_| casts.attach(world, owner)) else {
                    return Some(false);
                };
                casts.begin(world, place, handle, |world| {
                    rpg_godot::aim(world, owner, ability, event, target)
                })
            })
        };
        match done {
            Ok(None) => {}
            Ok(Some(succeeded)) => self.answer(state, task, succeeded),
            Err(_) => self.answer(state, task, false),
        }
    }

    /// The tasks whose cast ended since the last tick succeed or fail with it.
    pub(crate) fn finish_casts(&mut self) {
        if self.casts.is_empty() {
            return;
        }
        let casts = Rc::clone(&self.casts);
        if with_world(|world| casts.adopt(world)).is_err() {
            return;
        }
        for (place, succeeded) in casts.ended() {
            self.answer(place.state, place.task, succeeded);
        }
    }

    /// A state that was left takes its own cast with it, when it can be
    /// cancelled.
    pub(crate) fn cancel_casts_left(&mut self) {
        if self.casts.is_empty() {
            return;
        }
        let run = self.run.as_ref();
        let left = self.casts.leave(|place| {
            run.is_some_and(|run| {
                run.memory().duty_wait(place.state, place.task) == Some(place.wait)
            })
        });
        self.cancel_casts(left);
    }

    fn cancel_casts(&mut self, runs: Runs) {
        if runs.iter().all(Option::is_none) {
            return;
        }
        let cancel = move |world: &mut World| {
            for (handle, run) in runs.into_iter().flatten() {
                world.cancel_run(handle, run);
            }
        };
        let _guard = self.base_mut();
        if with_world(cancel).is_err() {
            with_world_or_later(cancel);
        }
    }

    /// After a restore: the casts still owed are waited for, not made again,
    /// and those only the replaced run waited for are cancelled.
    pub(crate) fn wait_for_restored_casts(&mut self, name: &str) {
        let mut owed = [None; MAX_TASKS];
        if let (Some(run), Some(code)) = (self.run.as_ref(), find(name)) {
            let memory = run.memory();
            let aims = memory.pending().filter_map(|(state, task, game)| {
                let Some(Duty::Aim { ability, .. }) = code.duty(state, task) else {
                    return None;
                };
                let wait = memory.duty_wait(state, task)?;
                game.is_none()
                    .then_some((CastAt { wait, state, task }, ability))
            });
            for (slot, aim) in owed.iter_mut().zip(aims) {
                *slot = Some(aim);
            }
        }
        if self.casts.is_empty() && owed.iter().all(Option::is_none) {
            return;
        }
        let (casts, owner) = (Rc::clone(&self.casts), self.owner);
        let taken = with_world(|world| {
            let owner = owner.filter(|owner| casts.attach(world, *owner));
            let grants = owed.map(|held| {
                let (place, ability) = held?;
                Some((place, grant_of(world, owner?, ability)))
            });
            let waits = grants.into_iter().flatten();
            let left = casts.restored(waits.filter_map(|(place, grant)| Some((place, grant?))));
            (grants, left)
        });
        let Ok((grants, left)) = taken else {
            return;
        };
        // Nothing can bring back a cast of an ability that is not granted.
        for (place, grant) in grants.into_iter().flatten() {
            if grant.is_none() {
                self.answer(place.state, place.task, false);
            }
        }
        self.cancel_casts(left);
    }

    /// Stop hearing the actor.
    pub(crate) fn deafen(&mut self) {
        let casts = Rc::clone(&self.casts);
        let detach = move |world: &mut World| casts.detach(world);
        with_world_or_later(detach);
    }
}
