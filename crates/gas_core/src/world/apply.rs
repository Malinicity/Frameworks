//! Admitting an application: the checks before anything is written.

use super::ability::PreparedGrant;
use super::{Notice, Purge, World, lend};
use crate::attributes::WriteJournal;
use crate::effects::{
    Actor, ApplicationResult, ApplicationStatus, CaptureActor, DurationPolicy, EffectContext,
    EffectDefinition, EffectSpec, EvaluationStatus, Refusal, Subject,
};
use crate::identity::{EffectHandle, EntityId};
use std::rc::Rc;

/// How long a chain of effects applying effects may grow.
pub(super) const MAX_CHAIN_DEPTH: u32 = 32;

/// What a commit brings to an application: the room its spec is written in, and for a cost the
/// journal that can undo it.
struct Reused<'j> {
    journal: Option<&'j mut WriteJournal>,
    room: &'j mut Rc<EffectSpec>,
}

/// What an application was allowed to do.
struct Judged {
    joins: Option<EffectHandle>,
    grants: Vec<PreparedGrant>,
    purge: Option<Purge>,
}

/// What an application has made ready and can still be undone.
pub(super) struct Staged<'j> {
    pub purge: Option<Purge>,
    pub grants: Vec<PreparedGrant>,
    /// Keeps the writes of a charge, so that they can be undone.
    pub journal: Option<&'j mut WriteJournal>,
}

impl World {
    /// A spec of `definition` as `source` would send it.
    pub fn make_spec(
        &self,
        source: Option<EntityId>,
        definition: &Rc<EffectDefinition>,
        level: f64,
    ) -> EffectSpec {
        let context = match source {
            Some(source) => EffectContext::from(self.effect_target(source)),
            None => EffectContext::default(),
        };
        let mut spec = EffectSpec::new(Rc::clone(definition), context, level);
        spec.source = source;
        spec
    }

    /// Apply a definition to a target, with the target as instigator when
    /// there is no source.
    pub fn apply(
        &mut self,
        target: EntityId,
        source: Option<EntityId>,
        definition: &Rc<EffectDefinition>,
        level: f64,
    ) -> ApplicationResult {
        let mut spec = self.make_spec(source, definition, level);
        if source.is_none() {
            spec.context = EffectContext::from(self.effect_target(target));
        }
        self.apply_spec(target, &mut spec)
    }

    /// Apply a spec. What it captures stays with it, for the next target.
    pub fn apply_spec(&mut self, target: EntityId, spec: &mut EffectSpec) -> ApplicationResult {
        let result = if self.entity(target).is_none() {
            ApplicationResult::refused(ApplicationStatus::InvalidSpec)
        } else if self.prepare_captures(spec) {
            self.admit(target, spec.clone(), None)
        } else {
            missing_capture()
        };
        self.emit(target, Notice::ApplicationFinished(result));
        result
    }

    /// Apply a spec of a commit in `room`, keeping in `journal` what a cost wrote.
    pub(super) fn apply_reusing(
        &mut self,
        target: EntityId,
        mut spec: EffectSpec,
        journal: Option<&mut WriteJournal>,
        room: &mut Rc<EffectSpec>,
    ) -> ApplicationResult {
        let result = if self.entity(target).is_none() {
            ApplicationResult::refused(ApplicationStatus::InvalidSpec)
        } else if self.prepare_captures(&mut spec) {
            self.admit(target, spec, Some(Reused { journal, room }))
        } else {
            missing_capture()
        };
        self.emit(target, Notice::ApplicationFinished(result));
        result
    }

    /// Send a spec from its source to another entity.
    pub fn apply_spec_to_target(
        &mut self,
        source: EntityId,
        spec: &mut EffectSpec,
        target: EntityId,
    ) -> ApplicationResult {
        if self.entity(source).is_none() {
            return ApplicationResult::refused(ApplicationStatus::InvalidSpec);
        }
        if spec.source.is_none() {
            spec.source = Some(source);
        }
        let result = self.apply_spec(target, spec);
        if result.is_ok() {
            let sent = Rc::new(spec.clone());
            self.emit(source, Notice::AppliedToTarget { target, spec: sent });
        }
        result
    }

    /// Resolve the authored timing and take what the source holds now.
    fn prepare_captures(&self, spec: &mut EffectSpec) -> bool {
        if spec.source.is_none()
            && let Some(Actor::Entity(instigator)) = spec.context.instigator
        {
            spec.source = Some(instigator);
        }
        let source = spec.source.and_then(|source| self.entity(source));
        self.resolve_timing(spec, source.map(|held| &held.attributes));
        if spec.source_tags.is_none() {
            let mut tags = Vec::new();
            if let Some(held) = source {
                tags.extend(held.tags.tags().map(|(tag, _)| tag));
            }
            spec.source_tags = Some(tags);
        }
        let definition = Rc::clone(&spec.definition);
        for execution in &definition.executions {
            for &capture in execution.required_captures() {
                spec.captures.register(capture);
            }
        }
        for modifier in &definition.modifiers {
            modifier
                .magnitude
                .required_captures(|capture| spec.captures.register(capture));
        }
        spec.captures
            .snapshot(CaptureActor::Source, source.map(|held| &held.attributes))
    }

    fn resolve_timing(
        &self,
        spec: &mut EffectSpec,
        source: Option<&crate::attributes::Attributes>,
    ) {
        let definition = Rc::clone(&spec.definition);
        let reading = crate::magnitudes::MagnitudeContext {
            level: spec.level,
            captures: &spec.captures,
            callers: &spec.callers,
            source_tags: spec.source_tags(),
            table: &self.table,
            source,
            target: None,
            target_tags: None,
        };
        let resolved = |magnitude: &Option<crate::magnitudes::Magnitude>| {
            magnitude
                .as_ref()
                .and_then(|magnitude| magnitude.resolve(&reading).ok())
        };
        let duration = resolved(&definition.duration_magnitude);
        let period = resolved(&definition.period_magnitude);
        if let Some(duration) = duration {
            spec.duration = duration;
        }
        if let Some(period) = period {
            spec.period = period;
        }
    }

    pub(super) fn immune(&mut self, target: EntityId, spec: &EffectSpec) -> bool {
        if self
            .entity(target)
            .is_none_or(|held| held.immunity_candidates().next().is_none())
        {
            return false;
        }
        let mut granted = lend(&mut self.scratch.tags);
        granted.extend(spec.definition.granted_tags());
        let subject = Subject {
            spec,
            granted: &granted,
            inhibited: None,
        };
        let immune = self.entity(target).is_some_and(|held| {
            held.immunity_candidates()
                .filter(|active| !active.inhibited())
                .any(|active| {
                    active
                        .spec()
                        .definition
                        .immunity()
                        .is_some_and(|query| query.matches(&self.table, &subject, &held.tags))
                })
        });
        granted.clear();
        self.scratch.tags.push(granted);
        immune
    }

    /// Whether the application may go on, getting ready what it needs to.
    fn judge(
        &mut self,
        target: EntityId,
        spec: &mut EffectSpec,
    ) -> Result<Judged, ApplicationResult> {
        let refused = |status| Err(ApplicationResult::refused(status));
        if !spec.duration.is_finite() || !spec.period.is_finite() {
            return refused(ApplicationStatus::InvalidSpec);
        }
        if spec.chain_depth > MAX_CHAIN_DEPTH {
            return refused(ApplicationStatus::ChainDepthExceeded);
        }
        if self.entity(target).is_none_or(|held| held.cleaning) {
            return refused(ApplicationStatus::InvalidSpec);
        }
        if self.immune(target, spec) {
            return refused(ApplicationStatus::Immune);
        }
        let definition = Rc::clone(&spec.definition);
        if !self.definition_holds(&definition) {
            return refused(ApplicationStatus::InvalidDefinition);
        }
        let mut joins = self.stack_candidate(target, spec);
        if let (Some(handle), Some(query)) = (joins, definition.remove_other())
            && !query.is_empty()
            && self.effect_matches(target, handle, query)
        {
            joins = None;
        }
        let Some(grants) = self.components_allow(target, spec, joins) else {
            return refused(ApplicationStatus::ComponentRejected);
        };
        let purge = definition
            .remove_other()
            .and_then(|query| self.stage_purge(target, query));
        let captured = self.entity(target).is_some_and(|held| {
            spec.captures
                .snapshot(CaptureActor::Target, Some(&held.attributes))
        });
        if !captured {
            return Err(self.rollback(
                target,
                spec,
                purge,
                ApplicationStatus::EvaluationFailed(Refusal::of(EvaluationStatus::MissingCapture)),
            ));
        }
        Ok(Judged {
            joins,
            grants,
            purge,
        })
    }

    fn admit(
        &mut self,
        target: EntityId,
        mut spec: EffectSpec,
        reused: Option<Reused<'_>>,
    ) -> ApplicationResult {
        let Judged {
            joins,
            grants,
            purge,
        } = match self.judge(target, &mut spec) {
            Ok(judged) => judged,
            Err(refused) => {
                // A refused spec goes back too, so that the room keeps its list of tags.
                if let Some(reused) = reused {
                    *Rc::make_mut(reused.room) = spec;
                }
                return refused;
            }
        };
        let (spec, journal) = match reused {
            Some(reused) => {
                // The room is one nobody else holds; were it held, its spec would be left alone.
                *Rc::make_mut(reused.room) = spec;
                (Rc::clone(reused.room), reused.journal)
            }
            None => (Rc::new(spec), None),
        };
        match joins {
            Some(handle) => self.reapply(target, handle, spec, purge),
            None => {
                let staged = Staged {
                    purge,
                    grants,
                    journal,
                };
                self.apply_new(target, spec, staged)
            }
        }
    }

    pub(super) fn effect_matches(
        &self,
        target: EntityId,
        handle: EffectHandle,
        query: &crate::effects::EffectQuery,
    ) -> bool {
        let Some(held) = self.entity(target) else {
            return false;
        };
        held.effect(handle).is_some_and(|active| {
            let subject = Subject {
                spec: &active.spec,
                granted: &active.granted_tags,
                inhibited: Some(active.inhibited()),
            };
            query.matches(&self.table, &subject, &held.tags)
        })
    }

    fn apply_new(
        &mut self,
        target: EntityId,
        spec: Rc<EffectSpec>,
        staged: Staged<'_>,
    ) -> ApplicationResult {
        let full = spec.definition.policy != DurationPolicy::Instant
            && self
                .entity(target)
                .is_some_and(|held| held.effects.len() >= usize::from(self.limits.effects));
        if full {
            let status = ApplicationStatus::CapacityExceeded;
            return self.rollback(target, &spec, staged.purge, status);
        }
        let Some(order) = self.entity_mut(target).map(|held| {
            held.orders += 1;
            held.orders
        }) else {
            return ApplicationResult::refused(ApplicationStatus::InvalidSpec);
        };
        let mut evaluation = self.evaluation();
        let stacks = spec.stack_count;
        let result = match self.evaluate(target, &spec, stacks, None, order, &mut evaluation) {
            Err(refusal) => {
                let failed = ApplicationStatus::EvaluationFailed(refusal);
                let result = self.rollback(target, &spec, staged.purge, failed);
                self.emit(target, Notice::Refused(refusal));
                result
            }
            Ok(()) if !self.modifiers_fit(target, 0, evaluation.contributions.len()) => {
                let status = ApplicationStatus::CapacityExceeded;
                self.rollback(target, &spec, staged.purge, status)
            }
            Ok(()) => self.commit(target, spec, &evaluation, order, staged),
        };
        self.recycle_evaluation(evaluation);
        result
    }

    pub(super) fn modifiers_fit(&self, target: EntityId, leaving: usize, coming: usize) -> bool {
        self.entity(target).is_some_and(|held| {
            held.modifiers_held().saturating_sub(leaving) + coming
                <= usize::from(self.limits.modifiers)
        })
    }

    /// Undo what an application had staged and answer with why.
    pub(super) fn rollback(
        &mut self,
        target: EntityId,
        spec: &EffectSpec,
        purge: Option<Purge>,
        status: ApplicationStatus,
    ) -> ApplicationResult {
        let restored = self.restore_purge(target, purge);
        self.discard_prepared(target, spec);
        ApplicationResult::refused(if restored {
            status
        } else {
            ApplicationStatus::RollbackFailed
        })
    }

    fn definition_holds(&self, definition: &EffectDefinition) -> bool {
        !definition.has_duplicate_components() && self.custom_components_hold(definition)
    }
}

fn missing_capture() -> ApplicationResult {
    ApplicationResult::refused(ApplicationStatus::EvaluationFailed(Refusal::of(
        EvaluationStatus::MissingCapture,
    )))
}
