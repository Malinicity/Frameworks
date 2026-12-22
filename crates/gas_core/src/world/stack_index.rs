//! What a search among the effects of one entity has to read, without looking at the others.
//!
//! Derived from `Entity::effects`, which keeps the order, the state and the ownership: where the
//! effects that stack are, by the key another application joins them by; which grant immunity;
//! whose requirements name a tag, by the tag named; where each stands, by its handle; and how
//! many modifiers they hold together. The lists of stacks, immunities and handles are kept in the
//! order of their key and then of their position; within one tag the requirements keep the order
//! they were filed in, so an effect that a refused application puts back is filed last.
//! Nothing here is a copy of an effect or a magnitude. The only writers of the effect list and of
//! the modifiers an effect holds keep them: admission, removal, a stack changing, the restoring
//! of a purge and the cleanup of the entity.

use super::entity::Entity;
use crate::attributes::Contribution;
use crate::effects::{ActiveEffect, StackingType};
use crate::identity::EntityId;
use crate::tags::{TagId, TagTable};
use std::rc::Rc;

/// The definition by address (never read through, never kept past the effect that holds it),
/// whether the effect ticks, and the source when each source has a stack of its own.
pub(super) type StackKey = (usize, bool, Option<EntityId>);

pub(super) fn key_of(active: &ActiveEffect) -> Option<StackKey> {
    let stacking = &active.spec.definition.stacking;
    if stacking.kind == StackingType::None {
        return None;
    }
    let source = match stacking.kind {
        StackingType::AggregateBySource => active.spec.source,
        _ => None,
    };
    Some((
        Rc::as_ptr(&active.spec.definition).addr(),
        active.is_periodic(),
        source,
    ))
}

impl Entity {
    /// The effect at `position` was just added to the list.
    pub(super) fn index_added(&mut self, position: usize) {
        for entry in &mut self.stacks {
            if usize::from(entry.1) >= position {
                entry.1 += 1;
            }
        }
        for entry in &mut self.needy {
            if usize::from(entry.1) >= position {
                entry.1 += 1;
            }
        }
        for held in &mut self.immunes {
            if usize::from(*held) >= position {
                *held += 1;
            }
        }
        for place in &mut self.places {
            if usize::from(place.1) >= position {
                place.1 += 1;
            }
        }
        let Ok(at) = u16::try_from(position) else {
            return;
        };
        let Some(active) = self.effects.get(position) else {
            return;
        };
        self.held_modifiers += active.contributions.len();
        if let Some(handle) = active.handle {
            insert_sorted(&mut self.places, (handle.number(), at));
        }
        let definition = &active.spec.definition;
        if definition.immunity().is_some() {
            insert_sorted(&mut self.immunes, at);
        }
        definition.requirement_tags(&mut |tag| file_last(&mut self.needy, tag, at));
        if let Some(key) = key_of(active) {
            insert_sorted(&mut self.stacks, (key, at));
        }
    }

    /// `taken` was just taken off the list, where it stood at `position`.
    pub(super) fn index_removed(&mut self, position: usize, taken: &ActiveEffect) {
        self.held_modifiers -= taken.contributions.len();
        self.immunes.retain(|held| usize::from(*held) != position);
        self.needy.retain(|entry| usize::from(entry.1) != position);
        self.stacks.retain(|entry| usize::from(entry.1) != position);
        self.places.retain(|place| usize::from(place.1) != position);
        let above = |held: &mut u16| {
            if usize::from(*held) > position {
                *held -= 1;
            }
        };
        self.immunes.iter_mut().for_each(above);
        self.needy.iter_mut().for_each(|entry| above(&mut entry.1));
        self.stacks.iter_mut().for_each(|entry| above(&mut entry.1));
        self.places.iter_mut().for_each(|place| above(&mut place.1));
    }

    /// Every effect was just taken off the list.
    pub(super) fn index_cleared(&mut self) {
        self.stacks.clear();
        self.immunes.clear();
        self.needy.clear();
        self.places.clear();
        self.held_modifiers = 0;
    }

    /// Give the effect at `position` other modifiers to hold; the only way those of an effect in
    /// the list change in number.
    pub(super) fn replace_contributions(&mut self, position: usize, with: &[Contribution]) {
        let Some(active) = self.effects.get_mut(position) else {
            return;
        };
        self.held_modifiers = self.held_modifiers - active.contributions.len() + with.len();
        active.contributions.clear();
        active.contributions.extend_from_slice(with);
    }

    /// The positions of the effects an application with this key could join, first in the list
    /// first.
    pub(super) fn stack_candidates(&self, key: StackKey) -> impl Iterator<Item = usize> {
        let from = self.stacks.partition_point(|held| held.0 < key);
        self.stacks
            .get(from..)
            .into_iter()
            .flatten()
            .take_while(move |entry| entry.0 == key)
            .map(|entry| usize::from(entry.1))
    }

    /// The effects that can make their holder immune, in the order of application. Whether one of
    /// them does is judged by the caller.
    pub(super) fn immunity_candidates(&self) -> impl Iterator<Item = &ActiveEffect> {
        self.immunes
            .iter()
            .filter_map(|at| self.effects.get(usize::from(*at)))
    }

    /// The positions filed under `named`, in the order they were filed.
    fn filed(&self, named: TagId) -> impl Iterator<Item = u16> {
        let from = self.needy.partition_point(|held| held.0 < named);
        self.needy
            .get(from..)
            .into_iter()
            .flatten()
            .take_while(move |entry| entry.0 == named)
            .map(|entry| entry.1)
    }

    /// Fill `into` with the positions of the effects whose requirements name one of the `changed`
    /// tags or a tag above one of them, each once and in the order of application.
    pub(super) fn requirement_candidates(
        &self,
        changed: &[TagId],
        table: &TagTable,
        into: &mut Vec<u16>,
    ) {
        into.clear();
        for member in changed.iter().flat_map(|tag| table.family(*tag)) {
            into.extend(self.filed(member));
        }
        into.sort_unstable();
        into.dedup();
    }

    /// The same for one tag that just moved, in the order the original reads them: what names
    /// the tag itself, then what names each tag above it from the nearest, each effect once.
    pub(super) fn requirement_candidates_of(
        &self,
        changed: TagId,
        table: &TagTable,
        into: &mut Vec<u16>,
    ) {
        into.clear();
        for (nearer, member) in table.family(changed).enumerate() {
            into.extend(self.filed(member).filter(|at| {
                self.effects.get(usize::from(*at)).is_some_and(|active| {
                    !table
                        .family(changed)
                        .take(nearer)
                        .any(|below| active.spec.definition.requirement_mentions(below))
                })
            }));
        }
    }
}

/// Put `entry` in its place in a sorted list, once.
fn insert_sorted<T: Copy + Ord>(list: &mut Vec<T>, entry: T) {
    if let Err(at) = list.binary_search(&entry) {
        list.insert(at, entry);
    }
}

/// File the effect at `at`, being added now, last among those of `named`, once.
fn file_last(list: &mut Vec<(TagId, u16)>, named: TagId, at: u16) {
    let end = list.partition_point(|held| held.0 <= named);
    if end.checked_sub(1).and_then(|last| list.get(last)) != Some(&(named, at)) {
        list.insert(end, (named, at));
    }
}

#[cfg(test)]
mod tests;
