//! Effects that hold only while the target's tags let them, and effects the
//! target's tags remove.

use super::publish::Receipts;
use super::{CuePhase, Notice, World, lend};
use crate::effects::{ActiveEffect, CueKind, PeriodInhibition, RemovalReason, WriteMode};
use crate::identity::{EffectHandle, EntityId};
use crate::tags::{TagChange, TagId};
use std::rc::Rc;

const MAX_REEVALUATION_PASSES: u32 = 64;

impl World {
    pub(super) fn begin_mutation(&mut self, entity: EntityId) {
        if let Some(held) = self.entity_mut(entity) {
            held.reevaluation.depth += 1;
        }
    }

    pub(super) fn end_mutation(&mut self, entity: EntityId) {
        let Some(held) = self.entity_mut(entity) else {
            return;
        };
        let state = &mut held.reevaluation;
        state.depth = state.depth.saturating_sub(1);
        if state.depth > 0 || !state.dirty {
            return;
        }
        let waiting = self.waiting_for_judgement(entity);
        self.reevaluate(entity, waiting);
    }

    /// The effects the collected changes are about.
    fn waiting_for_judgement(&mut self, entity: EntityId) -> Vec<EffectHandle> {
        let Some(held) = self.entity(entity) else {
            return self.handle_list();
        };
        if !held.reevaluation.all {
            return self.dependents(entity, None);
        }
        let mut list = self.handle_list();
        if let Some(held) = self.entity(entity) {
            list.extend(held.effects.iter().filter_map(ActiveEffect::handle));
        }
        list
    }

    /// The effects whose requirements name `changed`, nearest name first, or else one of the
    /// collected changes, in the order of application.
    fn dependents(&mut self, entity: EntityId, changed: Option<TagId>) -> Vec<EffectHandle> {
        let mut list = self.handle_list();
        let mut positions = lend(&mut self.scratch.positions);
        if let Some(held) = self.entity(entity) {
            let tags = match &changed {
                Some(tag) => std::slice::from_ref(tag),
                None => &held.reevaluation.tags,
            };
            match changed {
                Some(tag) => held.requirement_candidates_of(tag, &self.table, &mut positions),
                None => held.requirement_candidates(tags, &self.table, &mut positions),
            }
            let mentions = |active: &&ActiveEffect| {
                tags.iter().any(|tag| {
                    active
                        .spec()
                        .definition
                        .requirement_mentions_any(*tag, &self.table)
                })
            };
            list.extend(
                positions
                    .iter()
                    .filter_map(|at| held.effects.get(usize::from(*at)))
                    .filter(mentions)
                    .filter_map(ActiveEffect::handle),
            );
        }
        self.scratch.positions.push(positions);
        list
    }

    pub(super) fn tags_changed(&mut self, entity: EntityId, tag: TagId) {
        let Some(held) = self.entity_mut(entity) else {
            return;
        };
        if held.reevaluation.depth > 0 {
            held.reevaluation.dirty = true;
            held.reevaluation.tags.push(tag);
            return;
        }
        let list = self.dependents(entity, Some(tag));
        self.reevaluate(entity, list);
    }

    fn forget_what_moved(&mut self, entity: EntityId) {
        if let Some(held) = self.entity_mut(entity) {
            held.reevaluation.dirty = false;
            held.reevaluation.all = false;
            held.reevaluation.tags.clear();
        }
    }

    fn reevaluate(&mut self, entity: EntityId, mut over: Vec<EffectHandle>) {
        let Some(held) = self.entity_mut(entity) else {
            return;
        };
        if held.reevaluation.running {
            held.reevaluation.dirty = true;
            held.reevaluation.all = true;
            self.recycle(over);
            return;
        }
        held.reevaluation.running = true;
        self.begin_mutation(entity);
        let mut changed = self.handle_list();
        let mut converged = false;
        for _ in 0..MAX_REEVALUATION_PASSES {
            self.forget_what_moved(entity);
            changed.clear();
            // The handles come in list order, so each is looked for from where the last one was:
            // a pass reads the list once instead of once per effect.
            let mut near = 0;
            for index in 0..over.len() {
                let Some(handle) = over.get(index).copied() else {
                    break;
                };
                let found = self
                    .entity(entity)
                    .and_then(|held| held.position_from(handle, near));
                let Some(at) = found else {
                    continue;
                };
                let removed = self.remove_if_due(entity, handle, at);
                near = if removed { at } else { at + 1 };
                if removed || self.apply_ongoing(entity, handle, at) {
                    changed.push(handle);
                }
            }
            let dirty = self
                .entity(entity)
                .is_some_and(|held| held.reevaluation.dirty);
            if changed.is_empty() && !dirty {
                converged = true;
                break;
            }
            // Only the first pass is narrowed: one that follows a transition walks everything.
            over.clear();
            if let Some(held) = self.entity(entity) {
                over.extend(held.effects.iter().filter_map(ActiveEffect::handle));
            }
        }
        if !converged {
            for index in 0..changed.len() {
                let Some(handle) = changed.get(index).copied() else {
                    break;
                };
                if self.effect(handle).is_some() {
                    self.set_inhibited(entity, handle, true);
                    self.emit(entity, Notice::RequirementCycle(handle));
                }
            }
            self.forget_what_moved(entity);
        }
        self.recycle(changed);
        self.recycle(over);
        self.recompose_and_publish(entity, None);
        if let Some(held) = self.entity_mut(entity) {
            held.reevaluation.running = false;
        }
        self.end_mutation(entity);
    }

    /// `at` is where the effect of `handle` stands now.
    fn remove_if_due(&mut self, entity: EntityId, handle: EffectHandle, at: usize) -> bool {
        let due = self.entity(entity).is_some_and(|held| {
            held.effects.get(at).is_some_and(|active| {
                active
                    .spec()
                    .definition
                    .removal_query()
                    .is_some_and(|query| query.matches(&held.tags))
            })
        });
        if due {
            self.remove(entity, handle, RemovalReason::Explicit);
        }
        due
    }

    /// Whether the ongoing requirements of a definition hold on the target.
    fn ongoing_holds(&self, entity: EntityId, active: &ActiveEffect) -> bool {
        match active.spec().definition.ongoing_query() {
            Some(query) => self
                .entity(entity)
                .is_some_and(|held| query.matches(&held.tags)),
            None => true,
        }
    }

    fn apply_ongoing(&mut self, entity: EntityId, handle: EffectHandle, at: usize) -> bool {
        let found = self.entity(entity).and_then(|held| held.effects.get(at));
        let Some(active) = found else {
            return false;
        };
        let holds = self.ongoing_holds(entity, active);
        if active.inhibited() != holds {
            return false;
        }
        self.set_inhibited(entity, handle, !holds);
        true
    }

    pub(super) fn set_inhibited(
        &mut self,
        entity: EntityId,
        handle: EffectHandle,
        inhibited: bool,
    ) {
        let Some(active) = self.effect_mut(handle) else {
            return;
        };
        if active.inhibited == inhibited {
            return;
        }
        active.inhibited = inhibited;
        self.set_attached(entity, handle, !inhibited);
        if self
            .effect(handle)
            .is_some_and(|active| active.inhibited == inhibited)
        {
            self.emit(entity, Notice::InhibitionChanged { handle, inhibited });
        }
    }

    fn set_attached(&mut self, entity: EntityId, handle: EffectHandle, attached: bool) {
        if self
            .effect(handle)
            .is_none_or(|active| active.attached == attached)
        {
            return;
        }
        self.begin_mutation(entity);
        let receipts = self.stage_attachment(entity, handle, attached);
        let moved = self.recompose(entity);
        if attached {
            self.create_bindings(entity, handle);
        }
        self.publish_tags(entity, receipts);
        let spec = self.effect(handle).map(|active| Rc::clone(&active.spec));
        self.publish_attributes(entity, moved, spec.as_ref());
        self.finish_attachment(entity, handle, attached);
        self.end_mutation(entity);
    }

    /// Put the tags and modifiers of an effect on the target, or take them.
    pub(super) fn stage_attachment(
        &mut self,
        entity: EntityId,
        handle: EffectHandle,
        attached: bool,
    ) -> Receipts {
        let mut receipts = self.receipts();
        let Some(index) = self.entity(entity).and_then(|held| held.position(handle)) else {
            return receipts;
        };
        let mut at = 0;
        while let Some(tag) = self
            .entity(entity)
            .and_then(|held| held.effects.get(index))
            .filter(|active| active.attached != attached)
            .and_then(|active| active.granted_tags.get(at).copied())
        {
            if self.change_tag(entity, tag, attached, &mut receipts) == TagChange::Refused {
                self.emit(entity, Notice::TagRefused(tag));
            }
            at += 1;
        }
        if !attached {
            self.drop_bindings(handle);
        }
        let Some(held) = self.entity_mut(entity) else {
            return receipts;
        };
        let Some(active) = held.effects.get_mut(index) else {
            return receipts;
        };
        if active.attached == attached {
            return receipts;
        }
        active.attached = attached;
        if attached {
            let refused = held.attributes.add_contributions(&active.contributions);
            if refused.is_err() {
                active.contributions.clear();
            }
        } else {
            held.attributes.remove_contributions_of(active.order);
        }
        receipts
    }

    /// What follows once an attachment has been published.
    pub(super) fn finish_attachment(
        &mut self,
        entity: EntityId,
        handle: EffectHandle,
        attached: bool,
    ) {
        if self
            .effect(handle)
            .is_none_or(|active| active.attached != attached)
        {
            return;
        }
        if !attached {
            self.set_cues(entity, handle, CuePhase::Remove);
            return;
        }
        self.resume_periodic(entity, handle);
        if self.effect(handle).is_some_and(|active| active.attached) {
            self.set_cues(entity, handle, CuePhase::Add);
        }
    }

    /// Start or stop the persistent cues of an effect.
    fn set_cues(&mut self, entity: EntityId, handle: EffectHandle, phase: CuePhase) {
        let adding = phase == CuePhase::Add;
        let Some(active) = self.effect_mut(handle) else {
            return;
        };
        if active.cues_on == adding {
            return;
        }
        active.cues_on = adding;
        let spec = Rc::clone(&active.spec);
        self.emit_cues(entity, &spec, Some(handle), CueKind::Persistent, phase);
    }

    fn resume_periodic(&mut self, entity: EntityId, handle: EffectHandle) {
        let Some(active) = self.effect(handle) else {
            return;
        };
        if !active.is_periodic() || WriteMode::of(active.spec()) != WriteMode::BaseMutation {
            return;
        }
        match active.spec().definition.period_inhibition {
            PeriodInhibition::ExecuteImmediatelyOnUninhibit => {
                self.tick(entity, handle);
                self.restart_period(handle);
            }
            PeriodInhibition::ResetPeriodOnUninhibit => self.restart_period(handle),
            PeriodInhibition::SkipMissedTicks => {}
        }
    }

    pub(super) fn restart_period(&mut self, handle: EffectHandle) {
        if let Some(active) = self.effect_mut(handle) {
            active.restart_period();
        }
    }
}
