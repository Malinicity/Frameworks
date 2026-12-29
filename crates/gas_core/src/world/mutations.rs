//! Changes a game makes to an effect that holds.

use super::{Notice, World};
use crate::effects::{DurationPolicy, EffectRefusal};
use crate::identity::EffectHandle;
use crate::tags::TagId;
use std::rc::Rc;

impl World {
    /// Remove an effect, or only some of its stacks.
    pub fn remove_effect(
        &mut self,
        handle: EffectHandle,
        stacks: Option<u32>,
    ) -> Result<(), EffectRefusal> {
        let entity = handle.entity();
        let active = self.effect(handle).ok_or(EffectRefusal::HandleNotFound)?;
        if active.scoped {
            return Err(EffectRefusal::InvalidOperation);
        }
        let held = active.stack_count;
        match stacks {
            Some(0) => return Err(EffectRefusal::InvalidValue),
            Some(count) if count < held => return self.restacked(handle, held - count),
            _ => {}
        }
        self.end(entity, handle);
        Ok(())
    }

    pub(super) fn announce_time(&mut self, handle: EffectHandle) {
        if let Some(remaining) = self.effect(handle).map(|active| active.time_remaining) {
            self.emit(handle.entity(), Notice::TimeChanged { handle, remaining });
        }
    }

    /// The new level counts for what is computed from now on.
    pub fn set_effect_level(
        &mut self,
        handle: EffectHandle,
        level: f64,
    ) -> Result<(), EffectRefusal> {
        let active = self
            .effect_mut(handle)
            .ok_or(EffectRefusal::HandleNotFound)?;
        if !level.is_finite() || level < 0.0 {
            return Err(EffectRefusal::InvalidValue);
        }
        Rc::make_mut(&mut active.spec).level = level;
        let spec = Rc::clone(&active.spec);
        self.recompose_and_publish(handle.entity(), Some(&spec));
        self.announce_time(handle);
        Ok(())
    }

    pub fn set_stack_count(
        &mut self,
        handle: EffectHandle,
        count: u32,
    ) -> Result<(), EffectRefusal> {
        self.effect(handle).ok_or(EffectRefusal::HandleNotFound)?;
        if count == 0 {
            return Err(EffectRefusal::InvalidValue);
        }
        self.restacked(handle, count)?;
        self.announce_time(handle);
        Ok(())
    }

    fn restacked(&mut self, handle: EffectHandle, count: u32) -> Result<(), EffectRefusal> {
        let entity = handle.entity();
        if self.effect(handle).is_some_and(|active| active.scoped) {
            return Err(EffectRefusal::InvalidOperation);
        }
        let active = self.effect(handle).ok_or(EffectRefusal::HandleNotFound)?;
        let (order, leaving) = (active.order, active.contributions.len());
        let spec = Rc::clone(&active.spec);
        let mut evaluation = self.evaluation();
        let answer = self.evaluate(entity, &spec, count, Some(handle), order, &mut evaluation);
        let replaced = answer.is_ok()
            && self.modifiers_fit(entity, leaving, evaluation.contributions.len())
            && self.replace_stack(entity, handle, &spec, &evaluation, count);
        self.recycle_evaluation(evaluation);
        if !replaced {
            return Err(EffectRefusal::EvaluationFailed);
        }
        self.create_bindings(entity, handle);
        self.recompose_and_publish(entity, Some(&spec));
        Ok(())
    }

    pub fn update_set_by_caller(
        &mut self,
        handle: EffectHandle,
        tag: TagId,
        value: f64,
    ) -> Result<(), EffectRefusal> {
        let active = self
            .effect_mut(handle)
            .ok_or(EffectRefusal::HandleNotFound)?;
        if !Rc::make_mut(&mut active.spec).set_by_caller(tag, value) {
            return Err(EffectRefusal::InvalidValue);
        }
        let spec = Rc::clone(&active.spec);
        self.recompose_and_publish(handle.entity(), Some(&spec));
        self.announce_time(handle);
        Ok(())
    }

    pub fn set_effect_duration(
        &mut self,
        handle: EffectHandle,
        seconds: f64,
    ) -> Result<(), EffectRefusal> {
        let active = self
            .effect_mut(handle)
            .ok_or(EffectRefusal::HandleNotFound)?;
        if !seconds.is_finite() || seconds <= 0.0 {
            return Err(EffectRefusal::InvalidValue);
        }
        if active.policy() != DurationPolicy::Duration {
            return Err(EffectRefusal::InvalidOperation);
        }
        Rc::make_mut(&mut active.spec).duration = seconds;
        active.time_remaining = seconds;
        self.announce_time(handle);
        Ok(())
    }
}
