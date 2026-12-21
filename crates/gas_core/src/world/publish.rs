//! Telling what changed: attributes after they are composed, and tags with
//! the counts they had when they moved.

use super::{Notice, World, lend};
use crate::attributes::{AttributeError, Mutation};
use crate::effects::{EffectSpec, EvaluationStatus, Refusal};
use crate::identity::{AttributeId, EntityId};
use crate::tags::{TagChange, TagId, TagNotice};
use crate::values::is_equal_approx;
use std::rc::Rc;

/// Tag changes made and not told yet.
#[derive(Debug, Default)]
pub(super) struct Receipts {
    notices: Vec<TagNotice>,
    /// Each changed tag and where its notices end.
    tags: Vec<(TagId, usize)>,
}

impl World {
    /// Compose every attribute again and return what moved.
    pub(super) fn recompose(&mut self, entity: EntityId) -> Vec<Mutation> {
        let mut moved = lend(&mut self.scratch.mutations);
        let mut failed = None;
        if let Some(held) = self.entity_mut(entity) {
            let settled = held
                .attributes
                .recompose_all(false, |id, result| match result {
                    Ok(mutation) => moved.push(mutation),
                    Err(error) => failed = Some((id, error)),
                });
            if let (Err(error), None) = (settled, failed) {
                self.emit(entity, Notice::Refused(refusal(error, None)));
            }
        }
        if let Some((attribute, error)) = failed {
            self.emit(entity, Notice::Refused(refusal(error, Some(attribute))));
        }
        moved
    }

    /// Tell the values that still are what the mutation left.
    pub(super) fn publish_attributes(
        &mut self,
        entity: EntityId,
        mut moved: Vec<Mutation>,
        spec: Option<&Rc<EffectSpec>>,
    ) {
        let Some(epoch) = self.entity(entity).map(|held| held.epoch) else {
            return;
        };
        for index in 0..moved.len() {
            let Some(mutation) = moved.get(index).copied() else {
                break;
            };
            let Some(held) = self.entity(entity).filter(|held| held.epoch == epoch) else {
                break;
            };
            let stands = held
                .attributes
                .current(mutation.attribute)
                .is_some_and(|current| is_equal_approx(current, mutation.new_current));
            if mutation.current_changed && stands {
                self.publish_attribute(entity, mutation, spec);
            }
        }
        moved.clear();
        self.scratch.mutations.push(moved);
    }

    pub(super) fn publish_attribute(
        &mut self,
        entity: EntityId,
        mutation: Mutation,
        spec: Option<&Rc<EffectSpec>>,
    ) {
        self.emit(
            entity,
            Notice::AttributeChanged {
                attribute: mutation.attribute,
                old: mutation.old_current,
                new: mutation.new_current,
                spec: spec.map(Rc::clone),
            },
        );
        self.observed_changed(entity, mutation.attribute);
        self.request_reevaluation(entity);
    }

    pub(super) fn recompose_and_publish(
        &mut self,
        entity: EntityId,
        spec: Option<&Rc<EffectSpec>>,
    ) {
        let moved = self.recompose(entity);
        self.publish_attributes(entity, moved, spec);
    }

    /// Write a base value, as a game does outside any effect.
    pub fn set_base(
        &mut self,
        entity: EntityId,
        attribute: AttributeId,
        value: f64,
    ) -> Result<(), AttributeError> {
        let held = self.entity_mut(entity).ok_or(AttributeError::NotFound)?;
        let write = held.attributes.stage_base_write(attribute, value)?;
        if !held.attributes.commit_batch(&[write]) {
            return Err(AttributeError::Stale);
        }
        self.recompose_and_publish(entity, None);
        Ok(())
    }

    pub(super) fn receipts(&mut self) -> Receipts {
        lend(&mut self.scratch.receipts)
    }

    /// Move one tag and note what has to be told about it.
    pub(super) fn change_tag(
        &mut self,
        entity: EntityId,
        tag: TagId,
        add: bool,
        receipts: &mut Receipts,
    ) -> TagChange {
        let Some(held) = self
            .entities
            .get_mut(entity.slot() as usize)
            .and_then(Option::as_mut)
        else {
            return TagChange::None;
        };
        let change = if add {
            held.tags.add(&self.table, tag)
        } else {
            held.tags.remove(&self.table, tag)
        };
        if change == TagChange::Refused {
            receipts.notices.clear();
            return change;
        }
        held.tags.announce(&self.table, tag, change, |notice| {
            receipts.notices.push(notice)
        });
        if change != TagChange::None {
            receipts.tags.push((tag, receipts.notices.len()));
        }
        change
    }

    /// Tell the changes, judging requirements after each tag.
    pub(super) fn publish_tags(&mut self, entity: EntityId, mut receipts: Receipts) {
        let mut start = 0;
        for index in 0..receipts.tags.len() {
            let Some((tag, end)) = receipts.tags.get(index).copied() else {
                break;
            };
            for at in start..end {
                if let Some(notice) = receipts.notices.get(at).copied() {
                    self.tag_policies(entity, notice);
                    self.emit(entity, Notice::Tag(notice));
                }
            }
            start = end;
            self.tags_changed(entity, tag);
            self.request_reevaluation(entity);
        }
        receipts.notices.clear();
        receipts.tags.clear();
        self.scratch.receipts.push(receipts);
    }

    /// Start and stop the abilities that follow a tag, before anyone hears.
    fn tag_policies(&mut self, entity: EntityId, notice: TagNotice) {
        match notice {
            TagNotice::Added(tag) => self.tag_added_triggers(entity, tag),
            TagNotice::FamilyPresenceChanged(tag, present) => {
                self.tag_presence_triggers(entity, tag, present);
            }
            _ => {}
        }
    }

    /// Forget changes that were undone before anyone heard of them.
    pub(super) fn publish_nothing(&mut self, mut receipts: Receipts) {
        receipts.notices.clear();
        receipts.tags.clear();
        self.scratch.receipts.push(receipts);
    }

    fn move_tag(&mut self, entity: EntityId, tag: TagId, add: bool) -> TagChange {
        let mut receipts = self.receipts();
        let change = self.change_tag(entity, tag, add, &mut receipts);
        self.publish_tags(entity, receipts);
        change
    }

    pub fn add_tag(&mut self, entity: EntityId, tag: TagId) -> TagChange {
        self.move_tag(entity, tag, true)
    }

    pub fn remove_tag(&mut self, entity: EntityId, tag: TagId) -> TagChange {
        self.move_tag(entity, tag, false)
    }

    /// Drop a tag whatever its count.
    pub fn clear_tag(&mut self, entity: EntityId, tag: TagId) -> TagChange {
        let mut receipts = self.receipts();
        let mut change = TagChange::None;
        if let Some(held) = self
            .entities
            .get_mut(entity.slot() as usize)
            .and_then(Option::as_mut)
            .filter(|_| self.slots.contains(entity))
        {
            change = held.tags.clear(&self.table, tag);
            held.tags.announce(&self.table, tag, change, |notice| {
                receipts.notices.push(notice)
            });
            if change != TagChange::None {
                receipts.tags.push((tag, receipts.notices.len()));
            }
        }
        self.publish_tags(entity, receipts);
        change
    }

    /// Hold a tag exactly `count` times, telling each step. False when there
    /// is no room, and then nothing changed.
    pub fn set_tag_count(&mut self, entity: EntityId, tag: TagId, count: u32) -> bool {
        let mut receipts = self.receipts();
        let held_all = self.stage_tag_count(entity, tag, count, &mut receipts);
        self.publish_tags(entity, receipts);
        held_all
    }

    /// Set a count and note what has to be told, without telling it yet.
    pub(super) fn stage_tag_count(
        &mut self,
        entity: EntityId,
        tag: TagId,
        count: u32,
        receipts: &mut Receipts,
    ) -> bool {
        let Some(held) = self
            .entities
            .get_mut(entity.slot() as usize)
            .and_then(Option::as_mut)
            .filter(|_| self.slots.contains(entity))
        else {
            return false;
        };
        let table = &self.table;
        held.tags.set_exact(table, tag, count, |counts, change| {
            counts.announce(table, tag, change, |notice| receipts.notices.push(notice));
            receipts.tags.push((tag, receipts.notices.len()));
        })
    }

    /// Move a base value by `amount`.
    pub fn add_base(
        &mut self,
        entity: EntityId,
        attribute: AttributeId,
        amount: f64,
    ) -> Result<(), AttributeError> {
        let base = self
            .attributes(entity)
            .and_then(|held| held.base(attribute))
            .ok_or(AttributeError::NotFound)?;
        self.set_base(entity, attribute, base + amount)
    }
}

pub(super) fn status_of(error: AttributeError) -> EvaluationStatus {
    match error {
        AttributeError::NotFound => EvaluationStatus::AttributeNotFound,
        AttributeError::NonFinite => EvaluationStatus::NonFinite,
        AttributeError::DivisionByZero => EvaluationStatus::DivisionByZero,
        _ => EvaluationStatus::InvalidOperation,
    }
}

fn refusal(error: AttributeError, attribute: Option<AttributeId>) -> Refusal {
    Refusal {
        status: status_of(error),
        attribute,
    }
}
