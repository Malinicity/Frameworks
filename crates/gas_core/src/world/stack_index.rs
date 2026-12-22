//! What a search among the effects of one entity has to read, without looking at the others.
//!
//! Derived from `Entity::effects`, which keeps the order, the state and the ownership. Every list
//! holds positions of that list: the effects that stack, by the key another application joins
//! them by; the ones that grant immunity; and the ones whose requirements name a tag, by the tag
//! named. Entries are kept in the order of their key and then of their position, so that what is
//! found comes in the order of application. Nothing here is a copy of an effect or a magnitude.
//! The only writers of the effect list keep them: admission, removal, the restoring of a purge
//! and the cleanup of the entity.

use super::entity::Entity;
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
        let Ok(at) = u16::try_from(position) else {
            return;
        };
        let Some(active) = self.effects.get(position) else {
            return;
        };
        let definition = &active.spec.definition;
        if definition.immunity().is_some() {
            insert_sorted(&mut self.immunes, at);
        }
        definition.requirement_tags(&mut |tag| insert_sorted(&mut self.needy, (tag, at)));
        if let Some(key) = key_of(active) {
            insert_sorted(&mut self.stacks, (key, at));
        }
    }

    /// The effect at `position` was just taken off the list.
    pub(super) fn index_removed(&mut self, position: usize) {
        self.immunes.retain(|held| usize::from(*held) != position);
        self.needy.retain(|entry| usize::from(entry.1) != position);
        self.stacks.retain(|entry| usize::from(entry.1) != position);
        let above = |held: &mut u16| {
            if usize::from(*held) > position {
                *held -= 1;
            }
        };
        self.immunes.iter_mut().for_each(above);
        self.needy.iter_mut().for_each(|entry| above(&mut entry.1));
        self.stacks.iter_mut().for_each(|entry| above(&mut entry.1));
    }

    /// Every effect was just taken off the list.
    pub(super) fn index_cleared(&mut self) {
        self.stacks.clear();
        self.immunes.clear();
        self.needy.clear();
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
            let from = self.needy.partition_point(|held| held.0 < member);
            into.extend(
                self.needy
                    .get(from..)
                    .into_iter()
                    .flatten()
                    .take_while(|entry| entry.0 == member)
                    .map(|entry| entry.1),
            );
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
            let from = self.needy.partition_point(|held| held.0 < member);
            let named = self
                .needy
                .get(from..)
                .into_iter()
                .flatten()
                .take_while(|entry| entry.0 == member)
                .map(|entry| entry.1);
            into.extend(named.filter(|at| {
                !table
                    .family(changed)
                    .take(nearer)
                    .any(|below| self.needy.binary_search(&(below, *at)).is_ok())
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

#[cfg(test)]
mod tests;
