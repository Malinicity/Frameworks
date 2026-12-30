//! Writing an application that passed, and running a periodic tick.

use super::apply::Staged;
use super::{CuePhase, Notice, Purge, World};
use crate::attributes::{AttributeError, Mutation, WriteJournal};
use crate::effects::{
    ActiveEffect, ApplicationResult, ApplicationStatus, CueKind, DurationPolicy, EffectSpec,
    Evaluation, EvaluationStatus, ExecuteData, Refusal, Request,
};
use crate::identity::{AttributeId, EffectHandle, EntityId};
use crate::signals::{Actor, EventData};
use crate::values::is_equal_approx;
use std::rc::Rc;

/// The purged changes and the final ones as one change per attribute.
pub(super) fn merge(before: &[Mutation], moved: &mut Vec<Mutation>) {
    moved.retain(|mutation| mutation.current_changed);
    let changed = before.iter().filter(|mutation| mutation.current_changed);
    for (placed, earlier) in changed.enumerate() {
        let later = moved
            .iter()
            .skip(placed)
            .position(|mutation| mutation.attribute == earlier.attribute);
        let made = match later {
            Some(offset) => {
                let mut made = moved.remove(placed + offset);
                made.old_current = earlier.old_current;
                made.current_changed = !is_equal_approx(made.old_current, made.new_current);
                made
            }
            None => *earlier,
        };
        moved.insert(placed, made);
    }
}

impl World {
    pub(super) fn evaluate(
        &mut self,
        target: EntityId,
        spec: &EffectSpec,
        stacks: u32,
        handle: Option<EffectHandle>,
        order: u64,
        evaluation: &mut Evaluation,
    ) -> Result<(), Refusal> {
        evaluation.draw(spec, &mut *self.random);
        let held = self
            .entity(target)
            .ok_or(Refusal::of(EvaluationStatus::InvalidSpec))?;
        evaluation.run(&Request {
            spec,
            stacks,
            handle,
            order,
            table: &self.table,
            target: &held.attributes,
            target_tags: &held.tags,
            source: spec
                .source
                .and_then(|source| self.entity(source))
                .map(|source| &source.attributes),
            rules: &held.rules,
        })
    }

    /// Whether work begun at `epoch` on an application may go on.
    pub(super) fn owns(
        &self,
        target: EntityId,
        epoch: u64,
        handle: Option<EffectHandle>,
        spec: &Rc<EffectSpec>,
    ) -> bool {
        let Some(held) = self.entity(target) else {
            return false;
        };
        !held.cleaning
            && held.epoch == epoch
            && handle.is_none_or(|handle| {
                held.effect(handle)
                    .is_some_and(|active| Rc::ptr_eq(&active.spec, spec))
            })
    }

    pub(super) fn commit(
        &mut self,
        target: EntityId,
        spec: Rc<EffectSpec>,
        evaluation: &Evaluation,
        order: u64,
        staged: Staged<'_>,
    ) -> ApplicationResult {
        let Staged {
            purge,
            grants,
            mut journal,
        } = staged;
        let commits_base = spec.period <= 0.0;
        let instant = spec.definition.policy == DurationPolicy::Instant;
        // Lists that other effects left, for one that grants tags or modifies.
        let mut tags = Vec::new();
        if !instant && spec.definition.granted_tags().next().is_some() {
            tags = super::lend(&mut self.scratch.granted);
        }
        let mut contributions = Vec::new();
        if !instant && !evaluation.contributions.is_empty() {
            contributions = super::lend(&mut self.scratch.contributions);
        }
        let mut given = Vec::new();
        if !instant && !grants.is_empty() {
            given = super::lend(&mut self.scratch.given);
        }
        let Some(held) = self.entity_mut(target) else {
            return ApplicationResult::refused(ApplicationStatus::InvalidSpec);
        };
        let epoch = held.epoch;
        let written = !commits_base
            || match journal.as_deref_mut() {
                Some(journal) => held
                    .attributes
                    .commit_journaled(&evaluation.writes, journal),
                None => held.attributes.commit_batch(&evaluation.writes),
            };
        if !written {
            let refusal = Refusal::of(EvaluationStatus::InvalidOperation);
            let failed = ApplicationStatus::EvaluationFailed(refusal);
            return self.rollback(target, &spec, purge, failed);
        }
        let handle = if instant { None } else { held.handles.effect() };
        if let Some(handle) = handle {
            let mut active = ActiveEffect::new(Rc::clone(&spec), order, Some(handle));
            contributions.extend_from_slice(&evaluation.contributions);
            active.contributions = contributions;
            active.granted_tags = tags;
            active.granted_tags.extend(spec.definition.granted_tags());
            active.granted_abilities = given;
            held.effects.push(active);
            held.index_added(held.effects.len() - 1);
        }
        self.publish_commit(target, &spec, handle, purge);
        let owns = |world: &Self| world.owns(target, epoch, handle, &spec);
        if owns(self) && commits_base {
            self.notify_executed(target, &spec, handle, evaluation, journal);
        }
        if let Some(handle) = handle
            && owns(self)
        {
            self.emit(target, Notice::EffectAdded(handle));
        }
        if owns(self) {
            self.component_applied(target, &spec, handle, grants);
        }
        if owns(self) && plays_cues(&spec, evaluation) {
            let kind = CueKind::OnApplication;
            self.emit_cues(target, &spec, handle, kind, CuePhase::Execute);
        }
        if owns(self) {
            self.dispatch_events(target, &spec);
        }
        if owns(self) {
            let source = spec.source;
            let received = Rc::clone(&spec);
            self.emit(
                target,
                Notice::Received {
                    source,
                    spec: received,
                },
            );
        }
        if owns(self) {
            self.fire_on_application(target, &spec);
        }
        if commits_base && owns(self) {
            self.fire_from_execution(target, &evaluation.output.conditional, &spec);
        }
        if let Some(handle) = handle
            && owns(self)
            && spec.period > 0.0
            && spec.definition.execute_on_application
        {
            self.tick(target, handle);
        }
        ApplicationResult::applied(handle)
    }

    /// Attach a new effect, compose, commit what it purged and tell it all.
    fn publish_commit(
        &mut self,
        target: EntityId,
        spec: &Rc<EffectSpec>,
        handle: Option<EffectHandle>,
        purge: Option<Purge>,
    ) {
        self.begin_mutation(target);
        let receipts = handle.map(|handle| self.stage_initial_attachment(target, handle));
        let mut moved = self.recompose(target);
        match purge {
            Some(mut purge) => {
                self.merge_purged(&mut purge, &mut moved);
                self.commit_purge(target, purge);
            }
            None => merge(&[], &mut moved),
        }
        let still = |world: &Self| handle.is_none_or(|handle| world.effect(handle).is_some());
        if let Some(handle) = handle
            && still(self)
        {
            self.create_bindings(target, handle);
        }
        if let Some(receipts) = receipts {
            self.publish_tags(target, receipts);
        }
        if still(self) {
            self.publish_attributes(target, moved, Some(spec));
        }
        if let Some(handle) = handle
            && self.effect(handle).is_some_and(|active| active.attached)
        {
            self.finish_attachment(target, handle, true);
        }
        self.end_mutation(target);
    }

    fn stage_initial_attachment(
        &mut self,
        target: EntityId,
        handle: EffectHandle,
    ) -> super::publish::Receipts {
        let holds = self.entity(target).is_some_and(|held| {
            held.effect(handle).is_some_and(|active| {
                active
                    .spec
                    .definition
                    .ongoing_query()
                    .is_none_or(|query| query.matches(&held.tags))
            })
        });
        if let Some(active) = self.effect_mut(handle) {
            active.inhibited = !holds;
        }
        if holds {
            self.stage_attachment(target, handle, true)
        } else {
            self.receipts()
        }
    }

    /// Let the rules of the written sets answer, then drop meta values.
    pub(super) fn notify_executed(
        &mut self,
        target: EntityId,
        spec: &Rc<EffectSpec>,
        handle: Option<EffectHandle>,
        evaluation: &Evaluation,
        mut journal: Option<&mut WriteJournal>,
    ) {
        for executed in &evaluation.executed {
            let attribute = executed.write.attribute();
            let mut writes = super::lend(&mut self.scratch.totals);
            // Lists of totals come back as their last use left them.
            writes.clear();
            if let Some(held) = self.entity(target) {
                let set = held.attributes.set_of(attribute);
                if let Some((_, rules)) = held.rules.iter().find(|entry| Some(entry.0) == set) {
                    let data = ExecuteData {
                        spec,
                        handle,
                        attribute,
                        old_base: executed.old_base,
                        requested: executed.requested,
                        proposed: executed.proposed,
                        committed: executed.write.committed(),
                    };
                    rules.post_execute(&data, &held.attributes, &mut writes);
                }
            }
            for (written, value) in writes.drain(..) {
                let done = match journal.as_deref_mut() {
                    Some(journal) => self.write_owned(target, written, value, journal),
                    None => self.set_base(target, written, value),
                };
                if let Err(error) = done {
                    let status = super::publish::status_of(error);
                    self.emit(target, Notice::Refused(Refusal::new(status, written)));
                }
            }
            self.scratch.totals.push(writes);
            if let Some(held) = self.entity_mut(target) {
                held.attributes.clear_meta(attribute);
            }
        }
    }

    /// A write made on behalf of a charge. What cannot be kept in the
    /// journal spoils it, so that the charge is refused.
    fn write_owned(
        &mut self,
        target: EntityId,
        attribute: AttributeId,
        value: f64,
        journal: &mut WriteJournal,
    ) -> Result<(), AttributeError> {
        let held = self.entity_mut(target).ok_or(AttributeError::NotFound)?;
        let write = held
            .attributes
            .stage_base_write(attribute, value)
            .inspect_err(|_| journal.refuse_dependency())?;
        journal.commit_write(&mut held.attributes, &write);
        if !journal.is_valid() {
            return Err(AttributeError::Stale);
        }
        self.recompose_and_publish(target, None);
        Ok(())
    }

    pub(super) fn dispatch_events(&mut self, target: EntityId, spec: &Rc<EffectSpec>) {
        let Some(epoch) = self.entity(target).map(|held| held.epoch) else {
            return;
        };
        let definition = Rc::clone(&spec.definition);
        for &tag in definition.event_tags.iter().chain(&spec.dynamic_tags) {
            if self
                .entity(target)
                .is_none_or(|held| held.cleaning || held.epoch != epoch)
            {
                return;
            }
            let mut event = EventData::new(tag);
            event.instigator = match spec.context.instigator {
                Some(Actor::Entity(id)) => Some(id),
                // A body stands for the entity that sent the effect.
                _ => spec.source,
            };
            event.context = Some(spec.context);
            self.send_event(target, event);
        }
    }

    pub(super) fn emit_cues(
        &mut self,
        target: EntityId,
        spec: &Rc<EffectSpec>,
        handle: Option<EffectHandle>,
        kind: CueKind,
        phase: CuePhase,
    ) {
        // A removal is always told, so that nothing is left playing.
        let silenced = phase != CuePhase::Remove
            && self.entity(target).is_some_and(|held| held.cues_suppressed);
        if silenced {
            return;
        }
        let definition = Rc::clone(&spec.definition);
        for (binding, cue) in definition.cues.iter().enumerate() {
            if cue.kind == kind {
                self.emit(
                    target,
                    Notice::Cue {
                        phase,
                        tag: cue.tag,
                        kind,
                        binding,
                        spec: Rc::clone(spec),
                        handle,
                    },
                );
            }
        }
    }

    /// One period of a periodic effect.
    pub(super) fn tick(&mut self, target: EntityId, handle: EffectHandle) {
        let Some(held) = self.entity(target) else {
            return;
        };
        let epoch = held.epoch;
        let Some(active) = held.effect(handle).filter(|active| !active.inhibited()) else {
            return;
        };
        let spec = Rc::clone(&active.spec);
        let (order, stacks) = (active.order, active.stack_count);
        let mut evaluation = self.evaluation();
        let answer = self.evaluate(target, &spec, stacks, Some(handle), order, &mut evaluation);
        match answer {
            Ok(()) => self.commit_tick(target, epoch, handle, &spec, &evaluation),
            Err(refusal) => self.emit(target, Notice::Refused(refusal)),
        }
        self.recycle_evaluation(evaluation);
    }

    fn commit_tick(
        &mut self,
        target: EntityId,
        epoch: u64,
        handle: EffectHandle,
        spec: &Rc<EffectSpec>,
        evaluation: &Evaluation,
    ) {
        let written = self
            .entity_mut(target)
            .is_some_and(|held| held.attributes.commit_batch(&evaluation.writes));
        if !written {
            let refusal = Refusal::of(EvaluationStatus::InvalidOperation);
            self.emit(target, Notice::Refused(refusal));
            return;
        }
        self.recompose_and_publish(target, Some(spec));
        let owns = |world: &Self| {
            world.owns(target, epoch, Some(handle), spec)
                && world
                    .effect(handle)
                    .is_some_and(|active| !active.inhibited())
        };
        if owns(self) {
            self.notify_executed(target, spec, Some(handle), evaluation, None);
        }
        if owns(self) {
            self.component_executed(target, spec, handle);
        }
        if owns(self) {
            let executed = Rc::clone(spec);
            self.emit(
                target,
                Notice::EffectExecuted {
                    spec: executed,
                    handle: Some(handle),
                },
            );
        }
        if owns(self) && plays_cues(spec, evaluation) {
            let kind = CueKind::OnPeriodic;
            self.emit_cues(target, spec, Some(handle), kind, CuePhase::Execute);
        }
        if owns(self) {
            self.dispatch_events(target, spec);
        }
        if owns(self) {
            self.fire_from_execution(target, &evaluation.output.conditional, spec);
        }
    }
}

pub(super) fn plays_cues(spec: &EffectSpec, evaluation: &Evaluation) -> bool {
    !evaluation.output.suppress_cues
        && (!spec.definition.cues_need_a_change || evaluation.changed_a_number())
}
