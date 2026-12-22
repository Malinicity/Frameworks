//! Taking effects off: one at a time, by condition, all of them, and the
//! staged removal another effect asks for before it applies.

use super::publish::Receipts;
use super::{CuePhase, Notice, World};
use crate::attributes::Mutation;
use crate::effects::{ActiveEffect, CueKind, EffectQuery, RemovalReason, Subject};
use crate::identity::{EffectHandle, EntityId};
use crate::tags::TagId;
use std::rc::Rc;

/// Effects taken off and not told yet, so that a refused application can put
/// them back.
pub(super) struct Purge {
    /// Each with where it stood.
    removed: Vec<(usize, ActiveEffect)>,
    receipts: Receipts,
    pub moved: Vec<Mutation>,
}

impl World {
    /// Remove an active effect and tell why.
    pub(super) fn remove(
        &mut self,
        entity: EntityId,
        handle: EffectHandle,
        reason: RemovalReason,
    ) -> bool {
        let Some(held) = self.entity_mut(entity) else {
            return false;
        };
        let Some(index) = held.position(handle) else {
            return false;
        };
        let active = held.effects.remove(index);
        held.index_removed(index, &active);
        if active.attached {
            self.detach_removed(entity, &active);
        }
        self.drop_bindings(handle);
        self.component_removed(entity, &active);
        self.recompose_and_publish(entity, None);
        self.fire_on_removal(entity, &active, reason);
        self.publish_removed(entity, &active, reason);
        self.recycle_granted(active.granted_tags);
        true
    }

    /// Keep the list of an effect that left for one to come.
    pub(super) fn recycle_granted(&mut self, mut granted: Vec<TagId>) {
        if granted.capacity() > 0 {
            granted.clear();
            self.scratch.granted.push(granted);
        }
    }

    /// Detach an effect that is no longer in the list.
    fn detach_removed(&mut self, entity: EntityId, active: &ActiveEffect) {
        self.begin_mutation(entity);
        let mut receipts = self.receipts();
        for &tag in &active.granted_tags {
            self.change_tag(entity, tag, false, &mut receipts);
        }
        if let Some(held) = self.entity_mut(entity) {
            held.attributes.remove_contributions_of(active.order);
        }
        let moved = self.recompose(entity);
        self.publish_tags(entity, receipts);
        self.publish_attributes(entity, moved, Some(&active.spec));
        if active.cues_on {
            self.emit_cues(
                entity,
                &active.spec,
                active.handle,
                CueKind::Persistent,
                CuePhase::Remove,
            );
        }
        self.end_mutation(entity);
    }

    fn publish_removed(&mut self, entity: EntityId, active: &ActiveEffect, reason: RemovalReason) {
        if let Some(handle) = active.handle {
            self.emit(
                entity,
                Notice::EffectRemoved {
                    handle,
                    reason,
                    spec: Rc::clone(&active.spec),
                    stacks: active.stack_count,
                },
            );
        }
    }

    pub(super) fn matching(&mut self, entity: EntityId, query: &EffectQuery) -> Vec<EffectHandle> {
        let mut list = self.handle_list();
        if let Some(held) = self.entity(entity) {
            list.extend(
                held.effects
                    .iter()
                    .filter(|active| !active.scoped)
                    .filter(|active| {
                        let subject = Subject {
                            spec: &active.spec,
                            granted: &active.granted_tags,
                            inhibited: Some(active.inhibited),
                        };
                        query.matches(&self.table, &subject, &held.tags)
                    })
                    .filter_map(ActiveEffect::handle),
            );
        }
        list
    }

    fn remove_listed(
        &mut self,
        entity: EntityId,
        list: Vec<EffectHandle>,
        reason: RemovalReason,
    ) -> usize {
        for index in 0..list.len() {
            if let Some(handle) = list.get(index).copied() {
                self.remove(entity, handle, reason);
            }
        }
        let count = list.len();
        self.recycle(list);
        count
    }

    pub fn remove_matching(&mut self, entity: EntityId, query: &EffectQuery) -> usize {
        let list = self.matching(entity, query);
        self.remove_listed(entity, list, RemovalReason::Explicit)
    }

    /// The effects a condition holds for, newest first.
    fn newest_first(
        &mut self,
        entity: EntityId,
        wanted: impl Fn(&ActiveEffect) -> bool,
    ) -> Vec<EffectHandle> {
        let mut list = self.handle_list();
        if let Some(held) = self.entity(entity) {
            list.extend(
                held.effects
                    .iter()
                    .rev()
                    .filter(|active| !active.scoped && wanted(active))
                    .filter_map(ActiveEffect::handle),
            );
        }
        list
    }

    pub fn remove_effects_with_tag(&mut self, entity: EntityId, tag: TagId) -> usize {
        let list = self.newest_first(entity, |active| active.granted_tags.contains(&tag));
        self.remove_listed(entity, list, RemovalReason::Explicit)
    }

    pub fn remove_effects_from_source(
        &mut self,
        entity: EntityId,
        instigator: crate::effects::Actor,
    ) -> usize {
        let list = self.newest_first(entity, |active| {
            active.spec.context.instigator == Some(instigator)
        });
        self.remove_listed(entity, list, RemovalReason::SourceRemoved)
    }

    /// Remove every effect at once, as an entity is reset or leaves.
    pub(super) fn cleanup(&mut self, entity: EntityId) {
        let Some(held) = self.entity_mut(entity) else {
            return;
        };
        if held.cleaning {
            return;
        }
        held.cleaning = true;
        held.epoch += 1;
        if held.effects.is_empty() {
            held.cleaning = false;
            return;
        }
        // Appending leaves the entity its storage.
        let mut removed = Vec::with_capacity(held.effects.len());
        removed.append(&mut held.effects);
        held.index_cleared();
        self.begin_mutation(entity);
        let mut receipts = self.receipts();
        for active in &removed {
            if active.scoped
                && let Some(held) = self.entity_mut(entity)
            {
                for &tag in &active.granted_tags {
                    held.tags.unprotect(tag);
                }
            }
            if active.attached {
                for &tag in &active.granted_tags {
                    self.change_tag(entity, tag, false, &mut receipts);
                }
                if let Some(held) = self.entity_mut(entity) {
                    held.attributes.remove_contributions_of(active.order);
                }
            }
            if let Some(handle) = active.handle {
                self.drop_bindings(handle);
            }
        }
        let moved = self.recompose(entity);
        self.publish_tags(entity, receipts);
        self.publish_attributes(entity, moved, None);
        for active in &removed {
            if active.cues_on {
                self.emit_cues(
                    entity,
                    &active.spec,
                    active.handle,
                    CueKind::Persistent,
                    CuePhase::Remove,
                );
            }
            self.component_removed(entity, active);
        }
        self.end_mutation(entity);
        for active in removed {
            self.publish_removed(entity, &active, RemovalReason::Cleanup);
            self.recycle_granted(active.granted_tags);
        }
        if let Some(held) = self.entity_mut(entity) {
            held.cleaning = false;
        }
    }

    /// Take off what `query` picks, telling nothing yet.
    pub(super) fn stage_purge(&mut self, entity: EntityId, query: &EffectQuery) -> Option<Purge> {
        if query.is_empty() {
            return None;
        }
        let picked = self.matching(entity, query);
        let mut removed = Vec::new();
        let mut receipts = self.receipts();
        for index in (0..picked.len()).rev() {
            let Some(handle) = picked.get(index).copied() else {
                continue;
            };
            let Some(held) = self.entity_mut(entity) else {
                break;
            };
            let Some(at) = held.position(handle) else {
                continue;
            };
            let active = held.effects.remove(at);
            held.index_removed(at, &active);
            if active.attached {
                for &tag in &active.granted_tags {
                    self.change_tag(entity, tag, false, &mut receipts);
                }
                if let Some(held) = self.entity_mut(entity) {
                    held.attributes.remove_contributions_of(active.order);
                }
            }
            removed.push((at, active));
        }
        self.recycle(picked);
        if removed.is_empty() {
            self.publish_tags(entity, receipts);
            return None;
        }
        let moved = self.recompose(entity);
        Some(Purge {
            removed,
            receipts,
            moved,
        })
    }

    /// Put back what a refused application had taken off.
    pub(super) fn restore_purge(&mut self, entity: EntityId, purge: Option<Purge>) -> bool {
        let Some(mut purge) = purge else {
            return true;
        };
        let mut restored = true;
        while let Some((at, active)) = purge.removed.pop() {
            let mut unheard = self.receipts();
            if active.attached {
                for &tag in &active.granted_tags {
                    self.change_tag(entity, tag, true, &mut unheard);
                }
            }
            self.publish_nothing(unheard);
            if let Some(held) = self.entity_mut(entity) {
                if active.attached {
                    restored &= held
                        .attributes
                        .add_contributions(&active.contributions)
                        .is_ok();
                }
                let at = at.min(held.effects.len());
                held.effects.insert(at, active);
                held.index_added(at);
            }
        }
        self.publish_nothing(purge.receipts);
        let mut moved = self.recompose(entity);
        moved.clear();
        self.scratch.mutations.push(moved);
        restored
    }

    /// Tell what a purge took off, once the effect that asked for it holds.
    pub(super) fn commit_purge(&mut self, entity: EntityId, purge: Purge) {
        self.publish_tags(entity, purge.receipts);
        for mutation in purge.moved {
            if mutation.current_changed {
                self.publish_attribute(entity, mutation, None);
            }
        }
        for (_, active) in purge.removed {
            if let Some(handle) = active.handle {
                self.drop_bindings(handle);
            }
            if active.cues_on {
                self.emit_cues(
                    entity,
                    &active.spec,
                    active.handle,
                    CueKind::Persistent,
                    CuePhase::Remove,
                );
            }
            self.component_removed(entity, &active);
            self.fire_on_removal(entity, &active, RemovalReason::Cleanse);
            self.publish_removed(entity, &active, RemovalReason::Cleanse);
            self.recycle_granted(active.granted_tags);
        }
    }
}
