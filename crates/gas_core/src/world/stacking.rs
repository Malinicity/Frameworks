//! Joining an application to an effect already there, and what happens when a
//! stacked effect runs out.

use super::commit::{merge, plays_cues};
use super::{CuePhase, Notice, Purge, World};
use crate::effects::{
    ApplicationResult, ApplicationStatus, CueKind, DurationPolicy, EffectSpec, Evaluation,
    EvaluationStatus, OnReapplication, Refusal, RemovalReason, StackExpiration, StackingType,
    WriteMode,
};
use crate::identity::{EffectHandle, EntityId};
use std::rc::Rc;

impl World {
    pub(super) fn stack_candidate(
        &self,
        target: EntityId,
        spec: &EffectSpec,
    ) -> Option<EffectHandle> {
        let kind = spec.definition.stacking.kind;
        if kind == StackingType::None {
            return None;
        }
        if kind == StackingType::AggregateBySource && spec.source.is_none() {
            return None;
        }
        let source = (kind == StackingType::AggregateBySource)
            .then_some(spec.source)
            .flatten();
        let held = self.entity(target)?;
        let key = (
            Rc::as_ptr(&spec.definition).addr(),
            spec.period > 0.0,
            source,
        );
        held.effects.get(held.stack_candidates(key).next()?)?.handle
    }

    pub(super) fn reapply(
        &mut self,
        target: EntityId,
        handle: EffectHandle,
        spec: Rc<EffectSpec>,
        purge: Option<Purge>,
    ) -> ApplicationResult {
        let grows = self.effect(handle).is_some_and(|active| {
            let limit = active.spec.definition.stacking.limit;
            limit == 0 || active.stack_count < limit
        });
        if grows {
            return self.restack(target, handle, spec, true, purge);
        }
        self.overflow(target, handle, spec, purge)
    }

    fn overflow(
        &mut self,
        target: EntityId,
        handle: EffectHandle,
        spec: Rc<EffectSpec>,
        purge: Option<Purge>,
    ) -> ApplicationResult {
        let Some(original) = self.effect(handle).map(|active| Rc::clone(&active.spec)) else {
            let gone = ApplicationStatus::InvalidSpec;
            return self.rollback(target, &spec, purge, gone);
        };
        let definition = Rc::clone(&original.definition);
        let current = |world: &Self| {
            world
                .effect(handle)
                .is_some_and(|active| Rc::ptr_eq(&active.spec, &original))
        };
        self.emit(target, Notice::StackOverflowed(handle));
        if current(self) {
            self.apply_overflow_effects(target, &definition.stacking.overflow, &spec);
        }
        let result = if definition.stacking.deny_overflow || !current(self) {
            let denied = ApplicationStatus::StackOverflowDenied;
            self.rollback(target, &spec, purge, denied)
        } else {
            self.restack(target, handle, spec, false, purge)
        };
        if definition.stacking.clear_on_overflow {
            self.remove(target, handle, RemovalReason::StackOverflow);
        }
        result
    }

    fn restack(
        &mut self,
        target: EntityId,
        handle: EffectHandle,
        spec: Rc<EffectSpec>,
        grow: bool,
        purge: Option<Purge>,
    ) -> ApplicationResult {
        let Some(active) = self.effect(handle) else {
            let gone = ApplicationStatus::InvalidSpec;
            return self.rollback(target, &spec, purge, gone);
        };
        let (before, order) = (active.stack_count, active.order);
        let leaving = active.contributions.len();
        let after = if grow {
            before.saturating_add(1)
        } else {
            before
        };
        let mut evaluation = self.evaluation();
        let answer = self.evaluate(target, &spec, after, Some(handle), order, &mut evaluation);
        let result = match answer {
            Err(refusal) => {
                self.emit(target, Notice::Refused(refusal));
                let failed = ApplicationStatus::EvaluationFailed(refusal);
                self.rollback(target, &spec, purge, failed)
            }
            Ok(()) if !self.modifiers_fit(target, leaving, evaluation.contributions.len()) => {
                self.rollback(target, &spec, purge, ApplicationStatus::CapacityExceeded)
            }
            Ok(()) if !self.replace_stack(target, handle, &spec, &evaluation, after) => {
                let refusal = Refusal::of(EvaluationStatus::InvalidOperation);
                self.emit(target, Notice::Refused(refusal));
                let failed = ApplicationStatus::EvaluationFailed(refusal);
                self.rollback(target, &spec, purge, failed)
            }
            Ok(()) => {
                self.refresh_clocks(handle);
                self.publish_restack(target, handle, &spec, &evaluation, purge);
                if self.is_current(handle, &spec) {
                    self.emit(
                        target,
                        if grow {
                            Notice::StackChanged {
                                handle,
                                before,
                                after,
                            }
                        } else {
                            Notice::EffectRefreshed(handle)
                        },
                    );
                }
                ApplicationResult::applied(Some(handle))
            }
        };
        self.recycle_evaluation(evaluation);
        result
    }

    pub(super) fn is_current(&self, handle: EffectHandle, spec: &Rc<EffectSpec>) -> bool {
        self.effect(handle)
            .is_some_and(|active| Rc::ptr_eq(&active.spec, spec))
    }

    /// Exchange what an effect holds for what the new count asks for. The
    /// bindings of live magnitudes are made by the caller.
    pub(super) fn replace_stack(
        &mut self,
        target: EntityId,
        handle: EffectHandle,
        spec: &Rc<EffectSpec>,
        evaluation: &Evaluation,
        count: u32,
    ) -> bool {
        let Some(held) = self.entity_mut(target) else {
            return false;
        };
        if spec.period <= 0.0 && !held.attributes.commit_batch(&evaluation.writes) {
            return false;
        }
        self.drop_bindings(handle);
        let Some(held) = self.entity_mut(target) else {
            return false;
        };
        let Some(index) = held.position(handle) else {
            return false;
        };
        let Some(active) = held.effects.get_mut(index) else {
            return false;
        };
        if active.attached {
            held.attributes.remove_contributions_of(active.order);
        }
        if !Rc::ptr_eq(&active.spec, spec) {
            active.turns_remaining = spec.turns;
        }
        active.spec = Rc::clone(spec);
        active.stack_count = count;
        active.granted_tags.clear();
        active.granted_tags.extend(spec.definition.granted_tags());
        held.replace_contributions(index, &evaluation.contributions);
        held.effects.get(index).is_some_and(|active| {
            !active.attached
                || held
                    .attributes
                    .add_contributions(&active.contributions)
                    .is_ok()
        })
    }

    fn refresh_clocks(&mut self, handle: EffectHandle) {
        let Some(active) = self.effect_mut(handle) else {
            return;
        };
        let stacking = &active.spec.definition.stacking;
        let (duration, period) = (stacking.duration_refresh, stacking.period_reset);
        if duration == OnReapplication::Restart && active.policy() == DurationPolicy::Duration {
            active.time_remaining = active.spec.duration;
        }
        if period == OnReapplication::Restart && active.is_periodic() {
            active.restart_period();
        }
    }

    fn publish_restack(
        &mut self,
        target: EntityId,
        handle: EffectHandle,
        spec: &Rc<EffectSpec>,
        evaluation: &Evaluation,
        purge: Option<Purge>,
    ) {
        let mut moved = self.recompose(target);
        match purge {
            Some(mut purge) => {
                merge(&std::mem::take(&mut purge.moved), &mut moved);
                self.commit_purge(target, purge);
            }
            None => merge(&[], &mut moved),
        }
        if !self.is_current(handle, spec) {
            return;
        }
        self.create_bindings(target, handle);
        self.publish_attributes(target, moved, Some(spec));
        let current = |world: &Self| world.is_current(handle, spec);
        if current(self) && spec.period <= 0.0 {
            self.notify_executed(target, spec, Some(handle), evaluation, None);
        }
        if current(self) {
            self.component_applied(target, spec, Some(handle), Vec::new());
        }
        if current(self) && plays_cues(spec, evaluation) && !spec.definition.suppress_stacking_cues
        {
            let kind = CueKind::OnApplication;
            self.emit_cues(target, spec, Some(handle), kind, CuePhase::Execute);
        }
        if current(self) {
            self.dispatch_events(target, spec);
        }
        if current(self) {
            let received = Rc::clone(spec);
            let source = spec.source;
            self.emit(
                target,
                Notice::Received {
                    source,
                    spec: received,
                },
            );
        }
        if current(self) {
            self.fire_on_application(target, spec);
        }
    }

    /// The duration of an effect ran out.
    pub(super) fn expire(&mut self, target: EntityId, handle: EffectHandle) {
        let Some(active) = self.effect(handle) else {
            return;
        };
        let stacking = &active.spec.definition.stacking;
        let count = active.stack_count;
        let settled = match (stacking.kind, stacking.expiration) {
            (StackingType::None, _) | (_, StackExpiration::ClearEntireStack) => None,
            (_, StackExpiration::RemoveSingleStackAndRefreshDuration) => {
                (count > 1).then(|| count - 1)
            }
            (_, StackExpiration::RefreshDuration) => Some(count),
        };
        match settled {
            Some(count) => self.settle_expiring(target, handle, count),
            None => {
                self.remove(target, handle, RemovalReason::NaturalExpiration);
            }
        }
    }

    fn restart_clocks(&mut self, handle: EffectHandle) {
        let Some(active) = self.effect_mut(handle) else {
            return;
        };
        match active.policy() {
            DurationPolicy::Duration => active.time_remaining = active.spec.duration,
            DurationPolicy::TurnBased => active.turns_remaining = active.spec.definition.turns,
            _ => {}
        }
        if active.is_periodic() {
            active.restart_period();
        }
    }

    fn settle_expiring(&mut self, target: EntityId, handle: EffectHandle, count: u32) {
        let Some(active) = self.effect(handle) else {
            return;
        };
        let (before, order) = (active.stack_count, active.order);
        let spec = Rc::clone(&active.spec);
        let mut evaluation = self.evaluation();
        let answer = self.evaluate(target, &spec, count, Some(handle), order, &mut evaluation);
        let replaced = answer.and_then(|()| {
            if self.replace_stack(target, handle, &spec, &evaluation, count) {
                Ok(())
            } else {
                Err(Refusal::of(EvaluationStatus::InvalidOperation))
            }
        });
        self.restart_clocks(handle);
        match replaced {
            Ok(()) => {
                self.publish_settled(target, handle, &spec, &evaluation);
                if count != before && self.is_current(handle, &spec) {
                    self.emit(
                        target,
                        Notice::StackChanged {
                            handle,
                            before,
                            after: count,
                        },
                    );
                }
            }
            Err(refusal) => self.emit(target, Notice::Refused(refusal)),
        }
        self.recycle_evaluation(evaluation);
    }

    fn publish_settled(
        &mut self,
        target: EntityId,
        handle: EffectHandle,
        spec: &Rc<EffectSpec>,
        evaluation: &Evaluation,
    ) {
        let moved = self.recompose(target);
        if !self.is_current(handle, spec) {
            return;
        }
        if WriteMode::of(spec) == WriteMode::Contribution {
            self.create_bindings(target, handle);
        }
        self.publish_attributes(target, moved, Some(spec));
        if self.is_current(handle, spec) && spec.period <= 0.0 {
            self.notify_executed(target, spec, Some(handle), evaluation, None);
        }
    }
}
