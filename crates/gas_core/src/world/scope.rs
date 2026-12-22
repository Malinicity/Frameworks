//! What the scopes of an entity hold: counted tags, and effects that only grant
//! tags. They are exchanged as one change, nothing written unless all of it can
//! be and nothing told until it is all written, and only their holder takes them
//! away.

use super::publish::Receipts;
use super::{Notice, World, lend};
use crate::effects::{
    ActiveEffect, Component, DurationPolicy, EffectDefinition, EffectSpec, RemovalReason,
    StackingType,
};
use crate::identity::{EffectHandle, EntityId};
use crate::tags::TagId;
use std::rc::Rc;

/// What a scope asks an entity to hold.
#[derive(Clone, Debug, Default)]
pub struct ScopeSet {
    pub tags: Vec<TagId>,
    pub effects: Vec<Rc<EffectDefinition>>,
}

/// What one scope holds now, bound to its entity and to the life of it. It
/// cannot be copied: what it holds is given up once.
#[derive(Debug, Default)]
pub struct ScopeHold {
    owner: Option<(EntityId, u64)>,
    tags: Vec<TagId>,
    effects: Vec<EffectHandle>,
}

impl ScopeHold {
    /// A hold of nothing, with room for so many tags and effects.
    #[must_use]
    pub fn with_capacity(tags: usize, effects: usize) -> Self {
        Self {
            owner: None,
            tags: Vec::with_capacity(tags),
            effects: Vec::with_capacity(effects),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tags.is_empty() && self.effects.is_empty()
    }

    fn forget(&mut self) {
        self.owner = None;
        self.tags.clear();
        self.effects.clear();
    }
}

/// Why a scope change was not made. Nothing was touched.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScopeRefusal {
    /// The entity is gone or is being reset.
    Gone,
    /// A hold belongs to another entity.
    Foreign,
    /// A definition does more than grant tags while it stays.
    Unsupported,
    /// There is no room for the tags or the effects.
    Full,
    /// The entity is immune to one of the effects.
    Immune,
}

/// A change that was made and has not been told. Hand it to
/// [`World::publish_scope`].
#[derive(Debug)]
#[must_use]
pub struct ScopeChange {
    owner: EntityId,
    receipts: Receipts,
    left: Vec<ActiveEffect>,
    entered: Vec<EffectHandle>,
}

/// What a scope can hold: an effect that stays until it is taken and does
/// nothing but grant its tags meanwhile.
#[must_use]
pub fn holdable(definition: &EffectDefinition) -> bool {
    definition.policy == DurationPolicy::Infinite
        && definition.duration_magnitude.is_none()
        && definition.period == 0.0
        && definition.period_magnitude.is_none()
        && definition.stacking.kind == StackingType::None
        && definition.cues.is_empty()
        && definition.executions.is_empty()
        && definition.modifiers.is_empty()
        && definition.event_tags.is_empty()
        && !definition.has_duplicate_components()
        && definition.components.iter().all(|component| {
            matches!(
                component,
                Component::AssetTags(_) | Component::TargetTags(_)
            )
        })
}

fn note(changes: &mut Vec<(TagId, i64)>, tag: TagId, by: i64) {
    match changes.iter_mut().find(|change| change.0 == tag) {
        Some(change) => change.1 += by,
        None => changes.push((tag, by)),
    }
}

impl World {
    /// Give up what `holds` hold and take what `entering` asks for, level by
    /// level: `entering[i]` goes into `holds[i]`, and the holds beyond it are
    /// left empty. A tag that only changes hands never leaves the entity.
    pub fn stage_scope(
        &mut self,
        owner: EntityId,
        holds: &mut [ScopeHold],
        entering: &[Option<&ScopeSet>],
    ) -> Result<ScopeChange, ScopeRefusal> {
        let Some(epoch) = self.scope_epoch(owner, holds, entering)? else {
            // The entity is gone, and what it held with it.
            holds.iter_mut().for_each(ScopeHold::forget);
            return Ok(self.empty_change(owner));
        };
        // What was held before a reset is gone already.
        for hold in holds.iter_mut() {
            if hold.owner.is_some_and(|held| held != (owner, epoch)) {
                hold.forget();
            }
        }
        let mut specs = self.scope_specs(owner, entering)?;
        let mut changes = lend(&mut self.scratch.deltas);
        let admitted = self.admit_scope(owner, holds, entering, &specs, &mut changes);
        let change = admitted
            .map(|entered| self.write_scope(owner, holds, entering, &mut specs, entered, &changes));
        for (hold, set) in holds.iter_mut().zip(entering) {
            if let (Ok(_), Some(set)) = (&change, set) {
                hold.owner = Some((owner, epoch));
                hold.tags.extend_from_slice(&set.tags);
            }
        }
        if let Ok(change) = &change {
            let mut entered = change.entered.iter();
            for (hold, set) in holds.iter_mut().zip(entering) {
                let count = set.map_or(0, |set| set.effects.len());
                hold.effects.extend(entered.by_ref().take(count));
            }
        }
        changes.clear();
        self.scratch.deltas.push(changes);
        self.scratch.specs.append(&mut specs);
        self.scratch.spec_lists.push(specs);
        change
    }

    /// Tell a change, tags first and then the effects that left and entered.
    pub fn publish_scope(&mut self, change: ScopeChange) {
        let ScopeChange {
            owner,
            receipts,
            mut left,
            mut entered,
        } = change;
        self.begin_mutation(owner);
        self.publish_tags(owner, receipts);
        for active in left.drain(..) {
            if let Some(handle) = active.handle {
                self.emit(
                    owner,
                    Notice::EffectRemoved {
                        handle,
                        reason: RemovalReason::Explicit,
                        spec: Rc::clone(&active.spec),
                        stacks: active.stack_count,
                    },
                );
            }
            self.recycle_granted(active.granted_tags);
            if Rc::strong_count(&active.spec) == 1 {
                self.scratch.specs.push(active.spec);
            }
        }
        self.scratch.actives.push(left);
        for handle in entered.drain(..) {
            if self.effect(handle).is_some() {
                self.emit(owner, Notice::EffectAdded(handle));
            }
        }
        self.recycle(entered);
        self.end_mutation(owner);
    }

    fn empty_change(&mut self, owner: EntityId) -> ScopeChange {
        ScopeChange {
            owner,
            receipts: self.receipts(),
            left: lend(&mut self.scratch.actives),
            entered: self.handle_list(),
        }
    }

    /// Whether the holds and what is asked fit this entity, and the life of it
    /// they are for; none when the entity is gone and nothing is asked.
    fn scope_epoch(
        &self,
        owner: EntityId,
        holds: &[ScopeHold],
        entering: &[Option<&ScopeSet>],
    ) -> Result<Option<u64>, ScopeRefusal> {
        if holds
            .iter()
            .any(|hold| hold.owner.is_some_and(|held| held.0 != owner))
        {
            return Err(ScopeRefusal::Foreign);
        }
        if entering.len() > holds.len() {
            return Err(ScopeRefusal::Full);
        }
        let asks = entering.iter().any(Option::is_some);
        let Some(held) = self.entity(owner) else {
            return if asks {
                Err(ScopeRefusal::Gone)
            } else {
                Ok(None)
            };
        };
        if asks && (held.resetting || held.cleaning) {
            return Err(ScopeRefusal::Gone);
        }
        let mut sets = entering.iter().flatten();
        if !sets.all(|set| set.effects.iter().all(|effect| holdable(effect))) {
            return Err(ScopeRefusal::Unsupported);
        }
        Ok(Some(held.epoch))
    }

    /// The specs of the entering effects, parent first, in the room of ones that
    /// left. Refused when the entity is immune to one.
    fn scope_specs(
        &mut self,
        owner: EntityId,
        entering: &[Option<&ScopeSet>],
    ) -> Result<Vec<Rc<EffectSpec>>, ScopeRefusal> {
        let mut specs = lend(&mut self.scratch.spec_lists);
        for definition in entering.iter().flatten().flat_map(|set| &set.effects) {
            let mut made = self.make_spec(Some(owner), definition, 1.0);
            let mut room = self.scratch.specs.pop();
            let mut tags = Vec::new();
            if let Some(spare) = room.as_mut().and_then(Rc::get_mut)
                && let Some(kept) = spare.source_tags.take()
            {
                tags = kept;
            }
            tags.clear();
            if let Some(held) = self.entity(owner) {
                tags.extend(held.tags.tags().map(|(tag, _)| tag));
            }
            made.source_tags = Some(tags);
            let spec = match room.and_then(|mut room| {
                let spare = Rc::get_mut(&mut room)?;
                std::mem::swap(spare, &mut made);
                Some(room)
            }) {
                Some(reused) => reused,
                None => Rc::new(made),
            };
            let immune = self.immune(owner, &spec);
            specs.push(spec);
            if immune {
                self.scratch.specs.append(&mut specs);
                self.scratch.spec_lists.push(specs);
                return Err(ScopeRefusal::Immune);
            }
        }
        Ok(specs)
    }

    /// Check the room for the whole change and issue the handles it needs.
    /// Nothing that can be seen is written.
    fn admit_scope(
        &mut self,
        owner: EntityId,
        holds: &[ScopeHold],
        entering: &[Option<&ScopeSet>],
        specs: &[Rc<EffectSpec>],
        changes: &mut Vec<(TagId, i64)>,
    ) -> Result<Vec<EffectHandle>, ScopeRefusal> {
        let held = self.entity(owner).ok_or(ScopeRefusal::Gone)?;
        let mut leaving = 0;
        for hold in holds {
            for tag in &hold.tags {
                note(changes, *tag, -1);
            }
            for active in hold
                .effects
                .iter()
                .filter_map(|handle| held.effect(*handle))
            {
                leaving += 1;
                for tag in &active.granted_tags {
                    note(changes, *tag, -1);
                }
            }
        }
        for set in entering.iter().flatten() {
            for tag in &set.tags {
                note(changes, *tag, 1);
            }
            for tag in set.effects.iter().flat_map(|effect| effect.granted_tags()) {
                note(changes, tag, 1);
            }
        }
        let effects = held.effects.len().saturating_sub(leaving) + specs.len();
        if effects > usize::from(self.limits.effects) || !held.tags.fits(&self.table, changes) {
            return Err(ScopeRefusal::Full);
        }
        let mut entered = self.handle_list();
        let held = self.entity_mut(owner).ok_or(ScopeRefusal::Gone)?;
        for _ in specs {
            let Some(handle) = held.handles.effect() else {
                entered.clear();
                return Err(ScopeRefusal::Gone);
            };
            entered.push(handle);
        }
        Ok(entered)
    }

    /// Write an admitted change. None of its steps can be refused.
    fn write_scope(
        &mut self,
        owner: EntityId,
        holds: &mut [ScopeHold],
        entering: &[Option<&ScopeSet>],
        specs: &mut Vec<Rc<EffectSpec>>,
        entered: Vec<EffectHandle>,
        changes: &[(TagId, i64)],
    ) -> ScopeChange {
        let mut receipts = self.receipts();
        let mut left = lend(&mut self.scratch.actives);
        if let Some(held) = self.entity_mut(owner) {
            // Leaf first, as the levels are left.
            for hold in holds.iter().rev() {
                for tag in &hold.tags {
                    held.tags.unprotect(*tag);
                }
                for handle in hold.effects.iter().rev() {
                    let Some(at) = held.position(*handle) else {
                        continue;
                    };
                    let active = held.effects.remove(at);
                    held.index_removed(at, &active);
                    for tag in &active.granted_tags {
                        held.tags.unprotect(*tag);
                    }
                    left.push(active);
                }
            }
        }
        holds.iter_mut().for_each(ScopeHold::forget);
        self.move_tags(owner, changes, false, &mut receipts);
        for (spec, handle) in specs.drain(..).zip(&entered) {
            let mut tags = lend(&mut self.scratch.granted);
            tags.extend(spec.definition.granted_tags());
            let Some(held) = self.entity_mut(owner) else {
                break;
            };
            held.orders += 1;
            let mut active = ActiveEffect::new(spec, held.orders, Some(*handle));
            active.granted_tags = tags;
            active.attached = true;
            active.scoped = true;
            held.effects.push(active);
            held.index_added(held.effects.len() - 1);
        }
        self.move_tags(owner, changes, true, &mut receipts);
        if let Some(held) = self.entity_mut(owner) {
            for set in entering.iter().flatten() {
                let granted = set.effects.iter().flat_map(|effect| effect.granted_tags());
                for tag in set.tags.iter().copied().chain(granted) {
                    held.tags.protect(tag);
                }
            }
        }
        ScopeChange {
            owner,
            receipts,
            left,
            entered,
        }
    }

    /// Add, or remove, the holds the changes say.
    fn move_tags(
        &mut self,
        owner: EntityId,
        changes: &[(TagId, i64)],
        add: bool,
        receipts: &mut Receipts,
    ) {
        for (tag, by) in changes {
            if (*by > 0) == add {
                for _ in 0..by.unsigned_abs() {
                    self.change_tag(owner, *tag, add, receipts);
                }
            }
        }
    }
}
